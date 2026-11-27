//! Timing of the assembly pipeline on a large model.
//!
//! `cargo run --release --example bench -- [subdivisions=8] [cuts=3]`
//! (subdivisions 8 = 1.31 million triangles before cutting)

use splitter_assemble::bvh::Bvh;
use splitter_assemble::math::{normalize, Transform};
use splitter_assemble::refslice::{cut_plane, models, transformed};
use splitter_assemble::topo::surface_area;
use splitter_assemble::*;
use std::time::Instant;

fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    println!("{label:<44} {:>9.3} s", t.elapsed().as_secs_f64());
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let subdiv: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    let cuts: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    let model = timed("generate model", || models::blob(60.0, subdiv));
    println!(
        "model: {} triangles, {} vertices",
        model.triangles.len(),
        model.positions.len()
    );
    let n = normalize([0.2, 0.3, 0.93]);
    let pieces = timed("reference slicer (not part of the product)", || {
        let mut pieces = vec![model.clone()];
        for k in 0..cuts {
            let o = -25.0 + 50.0 * (k as f64 + 0.5) / cuts as f64 + 0.137;
            let mut next = Vec::new();
            for p in &pieces {
                let (a, b) = cut_plane(p, [n[0] * o, n[1] * o, n[2] * o], n);
                next.extend([a, b].into_iter().filter(|m| !m.triangles.is_empty()));
            }
            pieces = next;
        }
        pieces
    });
    println!(
        "pieces: {:?} triangles",
        pieces.iter().map(|p| p.triangles.len()).collect::<Vec<_>>()
    );

    // Scatter; one set with metadata, one without.
    let mut seed = 42u64;
    let mut rnd = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 11) as f64) / ((1u64 << 53) as f64) * 2.0 - 1.0
    };
    let mut with_meta = Vec::new();
    let mut without = Vec::new();
    let mut scatter = Vec::new();
    for (i, m) in pieces.iter().enumerate() {
        let s = Transform::translation([300.0 * rnd(), 300.0 * rnd(), 300.0 * rnd()]).after(
            &Transform::rotation(normalize([rnd(), rnd(), rnd() + 1.5]), 3.0 * rnd()),
        );
        let moved = transformed(m, &s);
        let mut o = Origin::for_part(
            "bench",
            format!("p{i}"),
            i as u32,
            pieces.len() as u32,
            &s.inverse().unwrap(),
            &moved,
        );
        o.filament = Some(i as u32 + 1);
        let json = o.to_json();
        let (p, fresh) = Part::with_origin(
            format!("p{i}"),
            moved.clone(),
            &Origin::parse(&json).unwrap(),
        );
        assert!(fresh);
        with_meta.push(p);
        without.push(Part::new(format!("p{i}"), moved));
        scatter.push(s);
    }

    println!("--- 1. by position (splitter:origin)");
    let asm = timed("assemble_by_origin incl. tolerance check", || {
        assemble_by_origin(&with_meta, &Tolerance::default())
    });
    println!(
        "    warnings: {:?}, contact pairs: {}, max penetration: {}",
        asm.warnings,
        asm.fit
            .pairs
            .iter()
            .filter(|p| p.contact_area > 0.0)
            .count(),
        asm.fit.max_penetration()
    );
    let no_check = BuildOptions {
        check_fit: None,
        ..Default::default()
    };
    let bodies = timed("build (separate bodies, no fit check)", || {
        build(&with_meta, &asm.transforms, &no_check)
    });
    println!(
        "    watertight: {}, bodies: {}, volume error: {:.3e}",
        bodies.is_watertight(),
        bodies.bodies.len(),
        (bodies.volume - model.signed_volume()).abs() / model.signed_volume()
    );
    let welded = timed("build (weld seams, no fit check)", || {
        build(
            &with_meta,
            &asm.transforms,
            &BuildOptions {
                mode: BodyMode::WeldSeams,
                fallback_to_bodies: false,
                ..no_check
            },
        )
    });
    println!(
        "    watertight: {}, triangles: {}, removed: {}, volume error: {:.3e}, area error: {:.3e}",
        welded.is_watertight(),
        welded.mesh.triangles.len(),
        welded.removed_triangles,
        (welded.volume - model.signed_volume()).abs() / model.signed_volume(),
        (welded.area - surface_area(&model)).abs() / surface_area(&model)
    );
    let hd = timed("hausdorff check (test only)", || {
        let b = Bvh::build(&model);
        welded
            .mesh
            .positions
            .iter()
            .map(|&p| b.closest(p, f64::INFINITY).unwrap().dist)
            .fold(0.0, f64::max)
    });
    println!("    welded result vs original: {hd:.3e} mm");

    println!("--- 2. by cut faces (no metadata)");
    let faces = timed("extract_planar_faces (all parts)", || {
        without
            .iter()
            .map(|p| extract_planar_faces(&p.mesh, &FaceOptions::default()))
            .collect::<Vec<_>>()
    });
    println!(
        "    faces per part: {:?}, outline points: {:?}",
        faces.iter().map(|f| f.len()).collect::<Vec<_>>(),
        faces
            .iter()
            .flat_map(|f| f.iter().map(|x| x.loops[0].points.len()))
            .collect::<Vec<_>>()
    );
    let prop = timed("propose_arrangement (faces+match+collision)", || {
        propose_arrangement(&without, None, &MatchOptions::default())
    });
    println!(
        "    placed: {}/{}, quality: {:.6}, steps: {}, conflicts: {}",
        without.len() - prop.unplaced.len(),
        without.len(),
        prop.quality,
        prop.steps.len(),
        prop.conflicts.len()
    );
    let anchor = prop
        .transforms
        .iter()
        .position(|t| *t == Some(Transform::IDENTITY))
        .unwrap_or(0);
    let reference = scatter[anchor];
    let mut worst: f64 = 0.0;
    for (i, m) in pieces.iter().enumerate() {
        if let Some(t) = prop.transforms[i] {
            let got = t.after(&scatter[i]);
            for &v in m.positions.iter().step_by(97) {
                let (a, b) = (got.apply(v), reference.apply(v));
                worst = worst.max(
                    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt(),
                );
            }
        }
    }
    println!("    placement error vs ground truth: {worst:.3e} mm");
    let welded2 = timed("build (weld seams) of the proposal", || {
        build(
            &without,
            &prop.transforms,
            &BuildOptions {
                mode: BodyMode::WeldSeams,
                fallback_to_bodies: false,
                ..no_check
            },
        )
    });
    println!(
        "    watertight: {}, volume error: {:.3e}",
        welded2.is_watertight(),
        (welded2.volume - model.signed_volume()).abs() / model.signed_volume()
    );

    println!("--- 3. manual session");
    let mut session = timed("ManualSession::new (face extraction)", || {
        ManualSession::new(&without, FaceOptions::default())
    });
    if let (Some(s), true) = (prop.steps.first(), !prop.steps.is_empty()) {
        let req = MateRequest::new(
            FaceRef {
                part: s.part,
                face: s.part_face,
            },
            FaceRef {
                part: s.onto,
                face: s.onto_face,
            },
        );
        let r = timed("mate with contour snap", || session.mate(&req));
        println!(
            "    snapped: {:?}",
            r.map(|r| (r.snapped, r.fit.map(|f| f.rms)))
        );
        timed("rotate 5 degrees + undo", || {
            let _ = session.rotate(s.part, 5.0);
            session.undo()
        });
    }
}
