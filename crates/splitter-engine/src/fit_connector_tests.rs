//! Fit to printer followed by connectors on the parts that lie on the bed.
use super::*;
use splitter_3mf::Document;
use splitter_fit::PrinterSpec;
use splitter_protocol::FitToPrinterResult;
use splitter_testkit::models;

fn call(command: &str, args: Value) -> Result<Value, EngineError> {
    let req = Request {
        id: 2,
        cmd: command.into(),
        args,
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&req)),
        Config::default(),
        Some(2),
    );
    match messages.last().unwrap() {
        Message::Result { data, .. } => Ok(data.clone()),
        Message::Error { error, .. } => Err(error.clone()),
        _ => panic!("{messages:?}"),
    }
}

fn printer() -> PrinterSpec {
    printer_of_height(60.0)
}

fn printer_of_height(height: f64) -> PrinterSpec {
    let mut p = PrinterSpec::rect("Small", 120.0, 120.0, height);
    p.margin = 1.0;
    p
}

/// A column too tall for the printer in every direction: it needs at least one cut.
fn column() -> splitter_mesh::Mesh {
    models::cylinder(25.0, 150.0, 48)
}

fn save(dir: &TestDir, mesh: &splitter_mesh::Mesh, project: bool) -> std::path::PathBuf {
    let path = dir.0.join(if project { "input.3mf" } else { "input.stl" });
    if project {
        std::fs::write(
            &path,
            Document::from_meshes(&[("Column", mesh)])
                .unwrap()
                .write()
                .unwrap(),
        )
        .unwrap();
    } else {
        write_stl(&path, &crate::project::from_shared(mesh.clone()));
    }
    path
}

fn pin(length: f64) -> Value {
    json!({"shape": "cylinder", "peg": "partial", "sizeMm": 6, "lengthMm": length, "clearanceMm": 0, "axialClearanceMm": 0})
}

fn fit(dir: &TestDir, path: &std::path::Path, cmd: &str, extra: Value) -> FitToPrinterResult {
    let mut args = json!({"input": path, "outputDir": dir.0.join("out"), "printer": printer()});
    if let Some(p) = extra.get("printer") {
        args["printer"] = p.clone();
    }
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    serde_json::from_value(call(cmd, args).unwrap()).unwrap()
}

#[test]
fn plan_fit_plans_connectors_on_every_cut_face_or_says_why_not() {
    let dir = TestDir::new("fit-conn-plan");
    let path = save(&dir, &column(), true);
    let plain = fit(&dir, &path, "plan_fit", json!({}));
    assert!(plain.connectors.is_none());
    let planned = fit(
        &dir,
        &path,
        "plan_fit",
        json!({"connectors": {"spec": pin(6.0), "count": {"kind": "fixed", "count": 2}}}),
    );
    let connectors = planned.connectors.expect("connectors planned");
    assert_eq!(connectors.error, None);
    let faces: usize = planned
        .plans
        .iter()
        .map(|p| p.plan["faces"].as_array().unwrap().len())
        .sum();
    assert!(faces >= 1);
    assert_eq!(connectors.pairs.len(), faces);
    for pair in &connectors.pairs {
        assert_eq!(pair.points.len(), 2);
        // On the cut face: inside the column's radius.
        for p in &pair.points {
            assert!(p[0].hypot(p[1]) < 25.0, "{p:?}");
        }
    }
    // Nothing is written by a plan.
    assert!(std::fs::read_dir(dir.0.join("out"))
        .unwrap()
        .next()
        .is_none());
    // A peg as wide as the face is refused early, with the plan still there.
    let mut wide = pin(6.0);
    wide["sizeMm"] = json!(48);
    let refused = fit(
        &dir,
        &path,
        "plan_fit",
        json!({"connectors": {"spec": wide, "count": {"kind": "fixed", "count": 1}}}),
    );
    assert!(!refused.plans.is_empty());
    let connectors = refused.connectors.unwrap();
    assert!(connectors.pairs.is_empty());
    assert_eq!(
        connectors.error.as_deref(),
        Some("connector_face_too_small")
    );
}

#[test]
fn plan_fit_refuses_connectors_when_a_part_would_no_longer_fit() {
    let dir = TestDir::new("fit-conn-blocked");
    let path = save(&dir, &column(), true);
    let mut tight = printer();
    tight.height = 50.5;
    tight.bed = splitter_fit::BedShape::Rect {
        width: 52.5,
        depth: 52.5,
    };
    let args = json!({"input": path, "printer": tight, "options": {"orientation": "fixed"},
        "connectors": {"spec": pin(12.0), "count": {"kind": "fixed", "count": 1}}});
    let result: FitToPrinterResult =
        serde_json::from_value(call("plan_fit", args).unwrap()).unwrap();
    assert!(result.plans.iter().all(|p| p.plan["allFit"] == true));
    let connectors = result.connectors.unwrap();
    // Upright parts as tall as the printer: a peg on top makes one too tall.
    assert_eq!(
        connectors.error.as_deref(),
        Some("connector_placement_blocked")
    );
    assert!(connectors.error_part.is_some());
}

#[test]
fn fit_writes_3mf_parts_for_an_stl_source_on_request() {
    let dir = TestDir::new("fit-conn-stl");
    let path = save(&dir, &column(), false);
    let result = fit(&dir, &path, "fit_to_printer", json!({"projectParts": true}));
    assert!(result.files.len() >= 2);
    for part in &result.files {
        assert!(part.part.file.ends_with(".3mf"), "{}", part.part.file);
        assert!(part.part.object_id.is_some());
    }
}

#[test]
fn connectors_on_placed_parts_need_a_printer() {
    let dir = TestDir::new("fit-conn-printer");
    let path = save(&dir, &column(), true);
    let result = fit(&dir, &path, "fit_to_printer", json!({}));
    let mut args = connector_args(&dir, &result, pin(6.0));
    args.as_object_mut().unwrap().remove("printer");
    let error = call("plan_connectors", args).unwrap_err();
    assert_eq!(error.detail.as_deref(), Some("printer_required"));
}

/// `add_connectors` arguments for every shared face of a fit result, as the window sends them.
fn connector_args(dir: &TestDir, result: &FitToPrinterResult, spec: Value) -> Value {
    connector_args_for(dir, result, spec, &printer())
}

fn connector_args_for(
    dir: &TestDir,
    result: &FitToPrinterResult,
    spec: Value,
    printer: &PrinterSpec,
) -> Value {
    let parts: Vec<Value> = result
        .files
        .iter()
        .map(|f| {
            json!({"input": dir.0.join("out").join(&f.part.file), "partId": f.part.part_id,
                "objectId": f.part.object_id, "caps": f.caps.iter().map(|c| &c.cap).collect::<Vec<_>>(),
                "placement": f.placement})
        })
        .collect();
    let mut pairs = Vec::new();
    for (i, f) in result.files.iter().enumerate() {
        for cap in &f.caps {
            let Some(pair) = &cap.cap.pair else { continue };
            let j = result
                .files
                .iter()
                .position(|o| o.part.part_id.as_ref() == Some(&pair.part_id))
                .unwrap();
            if j > i {
                pairs.push(json!({"capA": cap.cap.cap_id, "capB": pair.cap_id}));
            }
        }
    }
    let out = dir.0.join("connected");
    std::fs::create_dir_all(&out).unwrap();
    json!({"parts": parts, "pairs": pairs, "outputDir": out, "spec": spec,
        "count": {"kind": "fixed", "count": 1}, "minWallMm": 1.0, "printer": printer})
}

#[cfg(feature = "manifold")]
#[test]
fn connectors_after_fit_keep_the_volume_and_lay_every_part_on_the_bed() {
    let volume = models::cylinder_volume(25.0, 150.0, 48);
    // The pieces stand flat on their cut faces (at 60 mm three pieces rather than two halves
    // lying on their round side), so a part whose pegs would point into the bed is laid down
    // another way.
    for height in [60.0, 120.0] {
        for (name, spec) in [
            ("pin", pin(6.0)),
            (
                "dowel",
                json!({"shape": "cylinder", "peg": "body", "sizeMm": 6, "lengthMm": 6, "clearanceMm": 0, "axialClearanceMm": 0}),
            ),
        ] {
            let dir = TestDir::new(&format!("fit-conn-{name}-{height}"));
            let path = save(&dir, &column(), true);
            let gap = if height == 60.0 {
                let mut doc = Document::read(&std::fs::read(&path).unwrap()).unwrap();
                doc.package.set(
                    splitter_3mf::bambu::PROJECT_SETTINGS,
                    br#"{"enable_support":"1"}"#.to_vec(),
                );
                std::fs::write(&path, doc.write().unwrap()).unwrap();
                10.0
            } else {
                5.0
            };
            let spec_printer = printer_of_height(height);
            let fitted = fit(
                &dir,
                &path,
                "fit_to_printer",
                json!({"printer": spec_printer}),
            );
            assert!(fitted.files.len() >= 2);
            let args = connector_args_for(&dir, &fitted, spec, &spec_printer);
            let pairs = args["pairs"].as_array().unwrap().len();
            assert!(pairs >= 1);
            let planned = call("plan_connectors", args.clone()).unwrap();
            assert_eq!(planned["pairs"].as_array().unwrap().len(), pairs);
            let result: splitter_protocol::AddConnectorsResult =
                serde_json::from_value(call("add_connectors", args).unwrap()).unwrap();
            let dowels = result.parts.iter().filter(|p| p.dowel).count();
            assert_eq!(result.parts.len(), fitted.files.len() + dowels);
            assert_eq!(dowels, if name == "dowel" { pairs } else { 0 });
            // Standing pieces: the one with pegs pointing down is laid down anew. Elsewhere a part
            // may only move over the bed, so a peg sticking out sideways stays on it.
            let up = |t: [f64; 12]| crate::bed::up_of(&splitter_3mf::transform::Transform(t));
            let turned = result
                .parts
                .iter()
                .zip(&fitted.files)
                .filter(|(p, f)| {
                    let (a, b) = (up(p.placement.unwrap()), up(f.placement));
                    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < 0.999
                })
                .count();
            assert_eq!(fitted.files.len(), if height < 70.0 { 3 } else { 2 });
            let expected = usize::from(name == "pin");
            assert_eq!(turned, expected, "{name} at {height} mm");
            // Without clearance, every peg fills its socket exactly.
            let total: f64 = result.parts.iter().map(|p| p.volume_mm3).sum();
            assert!(
                (total - volume).abs() < 1e-4 * volume,
                "{name}: {total} vs {volume}"
            );
            let spec = spec_printer;
            // Parts and dowels on one plate never overlap: their boxes keep the minimum gap.
            let mut boxes: Vec<(usize, [f64; 3], [f64; 3])> = Vec::new();
            for (index, part) in result.parts.iter().enumerate() {
                assert!(part.watertight);
                let placement = part.placement.expect("every file lies on the bed");
                let file = dir.0.join("connected").join(&part.file);
                let doc = Document::read(&std::fs::read(file).unwrap()).unwrap();
                let objects = doc.build_objects().unwrap();
                assert_eq!(objects.len(), 1);
                let object = &objects[0];
                let mesh =
                    crate::project::to_shared(&crate::project::painted_mesh(&doc, object).unwrap());
                splitter_testkit::assert_watertight(&splitter_mesh::weld_vertices(&mesh, 0.0));
                assert!((mesh.signed_volume().abs() - part.volume_mm3).abs() < 1e-3);
                let (lo, hi) = mesh.bounding_box().unwrap();
                boxes.push((part.plate, lo, hi));
                assert!(lo[2].abs() < 1e-4, "{name} {}: {lo:?}", part.file);
                assert!(crate::bed::fits_box(
                    [lo[0] + 1e-4, lo[1] + 1e-4, 0.0],
                    [hi[0] - 1e-4, hi[1] - 1e-4, hi[2] - 1e-4],
                    &spec
                ));
                // It rests on its body, not on a peg tip: what touches the bed is wider than a peg.
                let ground: Vec<_> = mesh
                    .positions
                    .iter()
                    .filter(|p| p[2] < lo[2] + 1e-4)
                    .collect();
                let reach = ground
                    .iter()
                    .flat_map(|p| ground.iter().map(move |q| (p[0] - q[0]).hypot(p[1] - q[1])))
                    .fold(0.0, f64::max);
                assert!(part.dowel || reach > 20.0, "{name} {}: {reach}", part.file);
                // The file's transform is the placement the answer names, from model coordinates.
                if !part.dowel {
                    assert_eq!(part.object_id, Some(object.object_id));
                    let source = &fitted.files[index];
                    let before = Document::read(
                        &std::fs::read(dir.0.join("out").join(&source.part.file)).unwrap(),
                    )
                    .unwrap()
                    .build_objects()
                    .unwrap()
                    .remove(0)
                    .transform;
                    let model_to_bed = splitter_3mf::transform::Transform(placement);
                    let old = splitter_3mf::transform::Transform(source.placement);
                    let expected = before.then(&old.inverse().unwrap()).then(&model_to_bed);
                    for (x, y) in object.transform.0.iter().zip(expected.0) {
                        assert!((x - y).abs() < 1e-6);
                    }
                }
            }
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    let apart = a.0 != b.0
                        || (0..2).any(|k| {
                            a.1[k] >= b.2[k] + gap - 1e-4 || b.1[k] >= a.2[k] + gap - 1e-4
                        });
                    assert!(apart, "{name} at {height} mm: {a:?} {b:?}");
                }
            }
        }
    }
}

// These dense layouts can exceed the line protocol test driver's 10 s EOF
// timeout in a debug build. Exercise the same operations without that timer.
#[cfg(feature = "manifold")]
fn in_process(command: &str, args: Value) -> Result<Value, EngineError> {
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(std::io::sink()))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 1,
        stage: "read",
        last: None,
    };
    let operation = match command {
        "plan_connectors" => crate::ops_add_connectors::plan,
        "add_connectors" => crate::ops_add_connectors::run,
        _ => unreachable!(),
    };
    operation(
        serde_json::from_value(args).unwrap(),
        DEFAULT_MAX_FILE_BYTES,
        &AtomicBool::new(false),
        &mut progress,
    )
}

#[cfg(feature = "manifold")]
fn apply_dense_layout(args: Value) -> Value {
    in_process("add_connectors", args).unwrap()
}

#[cfg(feature = "manifold")]
fn points_per_pair(plan: &Value) -> Vec<usize> {
    let pairs = plan["pairs"].as_array().unwrap();
    pairs
        .iter()
        .map(|p| p["points"].as_array().unwrap().len())
        .collect()
}

#[cfg(feature = "manifold")]
#[test]
fn adjacent_fit_faces_use_the_same_socket_clearance_in_preview_and_placement() {
    for (width, depth, peg) in [
        (250., 60., "body"),
        (301., 40., "partial"),
        (301., 40., "body"),
    ] {
        let dir = TestDir::new("fit-adjacent");
        let path = save(&dir, &models::cuboid([width, depth, 120.]), true);
        let mut printer = PrinterSpec::rect("Small", 100., 100., 100.);
        printer.margin = 2.;
        let spec = json!({"shape":"cylinder","peg":peg,"sizeMm":10,"lengthMm":12,"clearanceMm":0.2,"axialClearanceMm":0.2});
        let count = json!({"kind":"area","cm2":4});
        let options = json!({"printer":printer,"options":{"orientation": if width == 250. { "free" } else { "fixed" }}});
        let fitted = fit(&dir, &path, "fit_to_printer", options.clone());
        let mut args = connector_args_for(&dir, &fitted, spec.clone(), &printer);
        args["count"] = count.clone();
        args["minWallMm"] = json!(1.2);
        args["minSpacingMm"] = json!(2);
        args["upright"] = json!(width != 250.);
        let mut preview = options;
        preview["connectors"] = json!({"spec":spec,"count":count,"minWallMm":1.2,"minSpacingMm":2});
        let plan = fit(&dir, &path, "plan_fit", preview).connectors.unwrap();
        assert_eq!(plan.error, None);
        let total: usize = plan.pairs.iter().map(|p| p.points.len()).sum();
        assert!(total >= if width == 250. { 70 } else { 61 });
        let saved_plan = call("plan_connectors", args.clone()).unwrap();
        let saved_total: usize = saved_plan["pairs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["points"].as_array().unwrap().len())
            .sum();
        assert_eq!(saved_total, total);
        let result = apply_dense_layout(args);
        assert_eq!(
            result["parts"].as_array().unwrap().len(),
            fitted.files.len() + if peg == "body" { total } else { 0 }
        );
    }
}

#[test]
fn fit_pairs_both_sections_when_a_later_cut_divides_one_side() {
    let dir = TestDir::new("fit-divided");
    let path = save(&dir, &models::cuboid([240.; 3]), true);
    let mut printer = PrinterSpec::rect("Small", 220., 220., 250.);
    printer.margin = 5.;
    let fitted = fit(&dir, &path, "fit_to_printer", json!({"printer":printer}));
    assert_eq!(fitted.files.len(), 3, "{:?}", fitted.files);
    assert!(
        fitted
            .files
            .iter()
            .all(|file| file.caps.len() == 2 && file.caps.iter().all(|cap| cap.cap.pair.is_some())),
        "{:?}",
        fitted.files
    );
    let mut args = connector_args_for(&dir, &fitted, pin(12.), &printer);
    args["count"] = json!({"kind":"area","cm2":4});
    args["spec"]["sizeMm"] = json!(10);
    args["spec"]["clearanceMm"] = json!(0.2);
    args["spec"]["axialClearanceMm"] = json!(0.2);
    args["minWallMm"] = json!(1.2);
    args["minSpacingMm"] = json!(2);
    let planned = call("plan_connectors", args.clone()).unwrap();
    assert_eq!(planned["pairs"].as_array().unwrap().len(), 3);
    #[cfg(feature = "manifold")]
    apply_dense_layout(args.clone());
    args["spec"]["shape"] = json!("none");
    args["rim"] = json!({"widthMm":3,"heightMm":4,"edgeDistanceMm":3,"clearanceMm":0.2});
    assert_eq!(
        call("plan_connectors", args.clone()).unwrap()["pairs"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    #[cfg(feature = "manifold")]
    {
        let out = dir.0.join("rims");
        std::fs::create_dir(&out).unwrap();
        args["outputDir"] = json!(out);
        apply_dense_layout(args);
    }
}

#[test]
fn two_large_cubes_keep_dowels_on_all_six_interfaces_within_the_part_limit() {
    let dir = TestDir::new("fit-two-large");
    let path = dir.0.join("two.3mf");
    let left = models::cuboid([240.; 3]);
    let mut right = left.clone();
    for p in &mut right.positions {
        p[0] += 420.;
    }
    let doc = Document::from_meshes(&[("Left", &left), ("Right", &right)]).unwrap();
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    let mut printer = PrinterSpec::rect("Small", 220., 220., 250.);
    printer.margin = 5.;
    let spec = json!({"shape":"cylinder","peg":"body","sizeMm":10,"lengthMm":12,"clearanceMm":0.2});
    let result = fit(
        &dir,
        &path,
        "plan_fit",
        json!({"printer":printer,"connectors":{"spec":spec}}),
    );
    let plan = result.connectors.unwrap();
    assert_eq!(plan.error, None);
    assert_eq!(plan.pairs.len(), 6);
    assert!(plan.pairs.iter().all(|pair| !pair.points.is_empty()));
    // The two ordinary faces keep the 64 dowels each had before the sections got any.
    let full = plan.pairs.iter().filter(|p| p.points.len() == 64).count();
    assert_eq!(full, 2);
    assert!(
        plan.pairs.iter().map(|p| p.points.len()).sum::<usize>() + 6
            <= splitter_protocol::MAX_PARTS
    );
}

/// Every shared face of a 240 mm model on a 220 mm bed, with 6 x 8 pegs by area.
#[cfg(feature = "manifold")]
fn fitted_240(dir: &TestDir, mesh: &splitter_mesh::Mesh) -> (usize, Value) {
    let path = save(dir, mesh, true);
    let mut printer = PrinterSpec::rect("Small", 220., 220., 250.);
    printer.margin = 5.;
    let fitted = fit(dir, &path, "fit_to_printer", json!({"printer":printer}));
    let spec =
        json!({"shape":"cylinder","peg":"partial","sizeMm":6,"lengthMm":8,"clearanceMm":0.2});
    let mut args = connector_args_for(dir, &fitted, spec, &printer);
    args["count"] = json!({"kind":"area","cm2":4});
    (args["pairs"].as_array().unwrap().len(), args)
}

#[cfg(feature = "manifold")]
#[test]
fn hollow_fit_parts_keep_their_connectors() {
    let dir = TestDir::new("fit-hollow");
    let (pairs, args) = fitted_240(&dir, &models::hollow_cube(240., 20.));
    // The ring-shaped cap that a later cut divides on one side only gets no pair.
    assert_eq!(pairs, 1);
    let plan = in_process("plan_connectors", args.clone()).unwrap();
    assert_eq!(points_per_pair(&plan), [28]);
    apply_dense_layout(args);
}

#[cfg(feature = "manifold")]
#[test]
fn a_section_without_room_does_not_refuse_the_other_faces() {
    // A notch along one edge runs close behind the divided cap.
    let notch = |n: f64| {
        let (a, b) = (240., 240. - n);
        models::extrude_polygon(&[[0., 0.], [a, 0.], [a, b], [b, b], [b, a], [0., a]], a)
    };
    let dir = TestDir::new("fit-notch");
    let (pairs, mut args) = fitted_240(&dir, &notch(20.));
    assert_eq!(pairs, 3);
    let plan = in_process("plan_connectors", args.clone()).unwrap();
    assert_eq!(points_per_pair(&plan), [64]);
    apply_dense_layout(args.clone());
    // A ridge on a section would push its part off the bed.
    let out = dir.0.join("rims");
    std::fs::create_dir(&out).unwrap();
    args["outputDir"] = json!(out);
    args["count"] = json!({"kind":"fixed","count":3});
    args["rim"] = json!({"widthMm":3,"heightMm":4,"edgeDistanceMm":3,"clearanceMm":0.2});
    let plan = in_process("plan_connectors", args.clone()).unwrap();
    assert_eq!(points_per_pair(&plan), [3, 3]);
    apply_dense_layout(args);
    // Placing sets exactly the planned dowels, also where sections stay plain.
    let dir = TestDir::new("fit-notch-dowels");
    let (pairs, mut args) = fitted_240(&dir, &notch(50.));
    assert_eq!(pairs, 3);
    args["spec"]["peg"] = json!("body");
    let plan = in_process("plan_connectors", args.clone()).unwrap();
    assert_eq!(points_per_pair(&plan), [64]);
    let placed = apply_dense_layout(args);
    let parts = placed["parts"].as_array().unwrap();
    assert_eq!(parts.iter().filter(|p| p["dowel"] == true).count(), 64);
}

#[cfg(feature = "manifold")]
#[test]
fn a_rim_that_cannot_be_cut_is_refused_in_the_preview_already() {
    let dir = TestDir::new("fit-rim-preview");
    let path = save(&dir, &models::cuboid([150.; 3]), true);
    let mut printer = PrinterSpec::rect("Small", 140., 140., 140.);
    printer.margin = 5.;
    let fitted = fit(&dir, &path, "fit_to_printer", json!({"printer":printer}));
    let spec =
        json!({"shape":"cylinder","peg":"partial","sizeMm":6,"lengthMm":8,"clearanceMm":0.2});
    let mut args = connector_args_for(&dir, &fitted, spec, &printer);
    args["count"] = json!({"kind":"fixed","count":4});
    args["rim"] = json!({"widthMm":3,"heightMm":4,"edgeDistanceMm":3,"clearanceMm":0.2});
    for tilt in [None, Some(15.)] {
        if let Some(degrees) = tilt {
            args["axis"] = json!("tilted");
            args["tiltDeg"] = json!(degrees);
        }
        // Grooves of neighbouring faces meet at the shared edge.
        for command in ["plan_connectors", "add_connectors"] {
            let error = in_process(command, args.clone()).unwrap_err();
            assert_eq!(
                error.detail.as_deref(),
                Some("rim_depth_collision"),
                "{command}"
            );
        }
    }
}
