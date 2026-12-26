use super::*;
use splitter_3mf::{model::TriColumn, Document};
use splitter_fit::{BedShape, KeepOut, PrinterSpec};
use splitter_protocol::FitToPrinterResult;

fn printer() -> PrinterSpec {
    let mut p = PrinterSpec::rect("Small", 1.1, 1.1, 1.1);
    p.margin = 0.0;
    p
}
fn options() -> serde_json::Value {
    json!({"orientation":"fixed", "bedRotation":"axisOnly", "searchOrientation":false,
        "minPartMm":0.1, "minWallMm":0.01, "samples":40})
}
fn request(
    dir: &TestDir,
    input: &std::path::Path,
    cmd: &str,
    printer: &PrinterSpec,
    options: serde_json::Value,
) -> Message {
    let req = Request {
        id: 2,
        cmd: cmd.into(),
        args: json!({"input":input,
        "outputDir":dir.0.join("out"), "printer":printer, "options":options}),
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&req)),
        Config::default(),
        Some(2),
    );
    messages
        .into_iter()
        .find(|m| m.id() == Some(2) && !matches!(m, Message::Progress { .. }))
        .unwrap()
}
fn success(message: Message) -> FitToPrinterResult {
    match message {
        Message::Result { data, .. } => serde_json::from_value(data).unwrap(),
        _ => panic!("{message:?}"),
    }
}
fn input(dir: &TestDir, mesh: &splitter_mesh::Mesh, project: bool) -> std::path::PathBuf {
    let path = dir.0.join(if project { "input.3mf" } else { "input.stl" });
    if project {
        std::fs::write(
            &path,
            Document::from_meshes(&[("Object", mesh)])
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
fn assert_parts(
    dir: &TestDir,
    result: &FitToPrinterResult,
    expected_volume: f64,
    spec: &PrinterSpec,
) {
    assert!(!result.already_fits);
    assert!(result.parts >= 2);
    assert_eq!(result.parts, result.files.len());
    let volume: f64 = result.files.iter().map(|p| p.part.volume_mm3).sum();
    assert!(
        (volume - expected_volume).abs() < 1e-5 * expected_volume,
        "{volume}"
    );
    for part in &result.files {
        assert!(part.part.watertight);
        assert!(part.part.bbox_min[2].abs() < 1e-7);
        assert!(part.part.bbox_max[2] <= spec.height + 1e-7);
        let path = dir.0.join("out").join(&part.part.file);
        assert!(path.is_file());
        let mesh = if part.part.file.ends_with("3mf") {
            let doc = Document::read(&std::fs::read(path).unwrap()).unwrap();
            let objects = doc.build_objects().unwrap();
            assert_eq!(objects.len(), 1);
            assert_eq!(splitter_3mf::origin::origin_parts(&doc).unwrap().len(), 1);
            let shared = crate::project::to_shared(
                &crate::project::painted_mesh(&doc, &objects[0]).unwrap(),
            );
            let roundtrip = Document::read_from(
                std::io::Cursor::new(doc.write().unwrap()),
                &Default::default(),
            )
            .unwrap();
            assert_eq!(
                roundtrip.build_objects().unwrap()[0].transform,
                objects[0].transform
            );
            shared
        } else {
            let bytes = std::fs::read(path).unwrap();
            crate::project::to_shared(
                &mesh_io::read_stl(std::io::Cursor::new(&bytes), bytes.len() as u64, &|| false)
                    .unwrap(),
            )
        };
        splitter_testkit::assert_watertight(&splitter_mesh::weld_vertices(&mesh, 0.0));
        let (lo, hi) = mesh.bounding_box().unwrap();
        for k in 0..3 {
            assert!((lo[k] - part.part.bbox_min[k]).abs() < 1e-5);
            assert!((hi[k] - part.part.bbox_max[k]).abs() < 1e-5);
        }
        for cap in &part.caps {
            assert!(cap.label.starts_with('A') || cap.label.starts_with('B'));
            if let Some(pair) = &cap.cap.pair {
                let other = result
                    .files
                    .iter()
                    .find(|p| p.part.part_id.as_ref() == Some(&pair.part_id))
                    .unwrap();
                let opposite = other
                    .caps
                    .iter()
                    .find(|c| c.cap.cap_id == pair.cap_id)
                    .unwrap();
                assert_eq!(opposite.cap.pair.as_ref().unwrap().cap_id, cap.cap.cap_id);
                assert_eq!(&opposite.label[1..], &cap.label[1..]);
                assert_ne!(opposite.label, cap.label);
            }
        }
    }
}

#[test]
fn fit_box_preview_stl_volume_and_pairs() {
    let dir = TestDir::new("fit-box");
    let mesh = splitter_testkit::models::cuboid([2.0, 1.0, 1.0]);
    let path = input(&dir, &mesh, false);
    let before = std::fs::read(&path).unwrap();
    let preview = success(request(&dir, &path, "plan_fit", &printer(), options()));
    assert_eq!(preview.parts, 0);
    assert!(preview.plans[0].plan["allFit"].as_bool().unwrap());
    assert!(std::fs::read_dir(dir.0.join("out"))
        .unwrap()
        .next()
        .is_none());
    let result = success(request(
        &dir,
        &path,
        "fit_to_printer",
        &printer(),
        options(),
    ));
    assert_parts(&dir, &result, 2.0, &printer());
    assert_eq!(result.parts, 2);
    assert!(result
        .files
        .iter()
        .flat_map(|p| &p.caps)
        .all(|c| c.cap.pair.is_some()));
    assert_eq!(before, std::fs::read(path).unwrap());
}

#[test]
fn fit_round_bed_and_corner_keepout() {
    for round in [false, true] {
        let dir = TestDir::new(if round { "fit-round" } else { "fit-keepout" });
        let path = input(
            &dir,
            &splitter_testkit::models::cuboid([2.0, 1.0, 1.0]),
            true,
        );
        let mut p = printer();
        if round {
            p.bed = BedShape::Circle { diameter: 1.6 };
        } else {
            p.bed = BedShape::Rect {
                width: 1.5,
                depth: 1.1,
            };
            p.keep_outs.push(KeepOut::rect([0.0, 0.0], [0.3, 0.3]));
        }
        let result = success(request(&dir, &path, "fit_to_printer", &p, options()));
        assert_parts(&dir, &result, 2.0, &p);
        for part in result.files {
            let lo = part.part.bbox_min;
            let hi = part.part.bbox_max;
            if round {
                for x in [lo[0], hi[0]] {
                    for y in [lo[1], hi[1]] {
                        assert!(x * x + y * y <= 0.64 + 1e-8);
                    }
                }
            } else {
                assert!(
                    splitter_fit::printer::overlap_area(
                        &p.keep_outs[0].outline,
                        [[lo[0], lo[1]], [hi[0], hi[1]]]
                    ) < 1e-8
                );
            }
        }
    }
}

#[test]
fn fit_painted_project_keeps_colour_and_transform() {
    let dir = TestDir::new("fit-paint");
    let mesh = splitter_testkit::models::cuboid([2.0, 1.0, 1.0]);
    let mut doc = Document::from_meshes(&[("Painted", &mesh)]).unwrap();
    let root = doc.root_model_path().to_owned();
    for object in doc.model_mut(&root).unwrap().objects_mut() {
        let m = object.mesh_mut().unwrap();
        m.tri_columns.push(TriColumn::from_values(
            "paint_color",
            (0..m.triangles.len()).map(|_| Some("481")),
        ));
    }
    for item in doc.model_mut(&root).unwrap().build_mut().elements_mut() {
        item.set_attr("transform", "0 1 0 -1 0 0 0 0 1 10 20 5");
    }
    doc.package.set("Auxiliaries/test.bin", vec![1, 2, 3]);
    let object = doc.build_objects().unwrap().remove(0);
    let source = crate::project::painted_mesh(&doc, &object).unwrap();
    let path = dir.0.join("input.3mf");
    let before = doc.write().unwrap();
    std::fs::write(&path, &before).unwrap();
    let result = success(request(
        &dir,
        &path,
        "fit_to_printer",
        &printer(),
        options(),
    ));
    assert_parts(&dir, &result, 2.0, &printer());
    let mut areas = std::collections::BTreeMap::<u32, f64>::new();
    for part in &result.files {
        let output =
            Document::read(&std::fs::read(dir.0.join("out").join(&part.part.file)).unwrap())
                .unwrap();
        assert_eq!(
            output.package.get("Auxiliaries/test.bin"),
            Some([1, 2, 3].as_slice())
        );
        let object = output.build_objects().unwrap().remove(0);
        assert_ne!(
            object.transform,
            splitter_3mf::transform::Transform::IDENTITY
        );
        let mut world = crate::project::painted_mesh(&output, &object).unwrap();
        crate::project::transform(
            &mut world,
            splitter_3mf::transform::Transform(part.placement)
                .inverse()
                .unwrap(),
        );
        let m = crate::project::to_shared(&world);
        for t in 0..m.triangles.len() {
            let corners = m.corners(t);
            let cap = part.caps.iter().any(|c| {
                corners.iter().all(|p| {
                    splitter_fit::geom::dot(
                        splitter_fit::geom::sub(*p, c.cap.centroid),
                        c.cap.normal,
                    )
                    .abs()
                        < 1e-7
                })
            });
            if !cap {
                *areas.entry(m.attr(t)).or_default() += m.triangle_area(t);
            }
        }
    }
    let expected = splitter_testkit::attr_areas(&crate::project::to_shared(&source));
    assert_eq!(areas.len(), expected.len());
    for (colour, area) in expected {
        assert!((areas[&colour] - area).abs() < 1e-7, "{areas:?}");
    }
    assert_eq!(before, std::fs::read(path).unwrap());
}

#[test]
fn fit_already_fits_and_invalid_requests() {
    let dir = TestDir::new("fit-errors");
    let path = input(&dir, &splitter_testkit::models::cube(1.0), false);
    let result = success(request(
        &dir,
        &path,
        "fit_to_printer",
        &printer(),
        options(),
    ));
    assert!(result.already_fits);
    assert_eq!(result.parts, 0);
    assert!(std::fs::read_dir(dir.0.join("out"))
        .unwrap()
        .next()
        .is_none());
    let mut p = printer();
    p.height = 0.0;
    assert!(matches!(
        request(&dir, &path, "plan_fit", &p, options()),
        Message::Error { .. }
    ));
    p = printer();
    p.keep_outs.push(KeepOut::rect([0.0, 0.0], [2.0, 2.0]));
    assert!(matches!(
        request(&dir, &path, "plan_fit", &p, options()),
        Message::Error { .. }
    ));
    let mut o = options();
    o["maxParts"] = json!(1);
    let path = input(
        &dir,
        &splitter_testkit::models::cuboid([2.0, 1.0, 1.0]),
        false,
    );
    assert!(
        matches!(request(&dir,&path,"fit_to_printer",&printer(),o),Message::Error {error,..} if error.code==ErrorKind::TooManyParts)
    );
    let sheet = splitter_mesh::Mesh::new(
        vec![[0., 0., 0.], [2., 0., 0.], [0., 1., 0.]],
        vec![[0, 1, 2]],
    );
    let path = input(&dir, &sheet, false);
    let result = success(request(&dir, &path, "plan_fit", &printer(), options()));
    assert_eq!(result.plans[0].plan["allFit"], false);
    assert!(
        matches!(request(&dir,&path,"fit_to_printer",&printer(),options()),
        Message::Error { error, .. } if error.detail.as_deref()==Some("part_does_not_fit") && error.params.get("part")==Some(&"0".to_string()))
    );
}

#[test]
fn fit_waisted_column_multiple_cuts() {
    let dir = TestDir::new("fit-waists");
    // The testkit has no named waisted-column fixture; construct it with its prism builder.
    let polygon = [
        [0., 0.],
        [10., 0.],
        [10., 15.],
        [6., 20.],
        [10., 25.],
        [10., 40.],
        [6., 45.],
        [10., 50.],
        [10., 65.],
        [0., 65.],
        [0., 50.],
        [4., 45.],
        [0., 40.],
        [0., 25.],
        [4., 20.],
        [0., 15.],
    ];
    let mut mesh = splitter_testkit::models::extrude_polygon(&polygon, 10.0);
    for p in &mut mesh.positions {
        *p = [p[0], -p[2], p[1]];
    }
    let path = input(&dir, &mesh, true);
    let mut p = PrinterSpec::rect("Column", 20., 20., 24.);
    p.margin = 0.;
    let volume = splitter_fit::mesh_ops::volume_centroid(&mesh).0;
    let result = success(request(&dir, &path, "fit_to_printer", &p, options()));
    assert_parts(&dir, &result, volume, &p);
    assert!(result.parts >= 3);
}

#[test]
fn fit_cancellation_cleans_written_parts() {
    struct CancelWriter(Arc<AtomicBool>);
    impl Write for CancelWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if String::from_utf8_lossy(bytes).contains("\"stage\":\"write\"") {
                self.0.store(true, Ordering::Relaxed);
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let dir = TestDir::new("fit-cancel");
    let path = input(
        &dir,
        &splitter_testkit::models::cuboid([2.0, 1.0, 1.0]),
        false,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(CancelWriter(cancel.clone())))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 2,
        stage: "read",
        last: None,
    };
    let args = splitter_protocol::FitToPrinterArgs {
        input: path.to_string_lossy().into_owned(),
        output_dir: Some(dir.0.join("out").to_string_lossy().into_owned()),
        printer: json!(printer()),
        options: options(),
        connectors: None,
        project_parts: false,
    };
    let error = crate::ops_fit_to_printer::run(args, false, 1024 * 1024, &cancel, &mut progress)
        .unwrap_err();
    assert_eq!(error.code, ErrorKind::Cancelled);
    assert!(std::fs::read_dir(dir.0.join("out"))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn fit_defaults_multi_object_and_rotation_in_build_transform() {
    let dir = TestDir::new("fit-defaults");
    let mesh = splitter_testkit::models::cuboid([1.0, 1.0, 4.0]);
    let doc = Document::from_meshes(&[("One", &mesh), ("Two", &mesh)]).unwrap();
    let path = dir.0.join("input.3mf");
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    let mut p = PrinterSpec::rect("Flat", 2.1, 1.1, 1.1);
    p.margin = 0.0;
    let result = success(request(&dir, &path, "fit_to_printer", &p, json!({})));
    assert_parts(&dir, &result, 8.0, &p);
    assert_eq!(result.plans.len(), 2);
    assert!(result
        .files
        .iter()
        .any(|part| part.placement[..9] != [1., 0., 0., 0., 1., 0., 0., 0., 1.]));
    for part in result.files {
        let output =
            Document::read(&std::fs::read(dir.0.join("out").join(part.part.file)).unwrap())
                .unwrap();
        let object = output.build_objects().unwrap().remove(0);
        assert_eq!(object.transform.0, part.placement);
        let local = output.resolve_object(object.object_id).unwrap().mesh;
        // The original tall-axis direction is retained in the local geometry.
        let (lo, hi) = local.bounding_box().unwrap();
        assert!(hi[2] - lo[2] > 1.1);
    }
}

#[test]
fn fit_parts_keep_source_gap_in_execution_and_preview() {
    for (supports, requested_gap, expected_gap) in
        [(false, 0.0, 5.0), (true, 0.0, 10.0), (true, 15.0, 15.0)]
    {
        let dir = TestDir::new("fit-arrange");
        let mesh = splitter_testkit::models::cuboid([90.0, 10.0, 10.0]);
        let path = input(&dir, &mesh, supports);
        if supports {
            let mut doc = Document::read(&std::fs::read(&path).unwrap()).unwrap();
            doc.package.set(
                splitter_3mf::bambu::PROJECT_SETTINGS,
                br#"{"enable_support":"1"}"#.to_vec(),
            );
            std::fs::write(&path, doc.write().unwrap()).unwrap();
        }
        let mut spec = PrinterSpec::rect("Plate", 50.0, 50.0, 11.0);
        spec.margin = 0.0;
        let mut opts = options();
        opts["partGapMm"] = json!(requested_gap);
        let result = success(request(&dir, &path, "fit_to_printer", &spec, opts.clone()));
        assert_parts(&dir, &result, 9000.0, &spec);
        assert_eq!(result.parts, 2);
        assert_eq!(result.plates, 1);
        let (a, b) = (&result.files[0].part, &result.files[1].part);
        assert!(result.files.iter().all(|f| f.plate == 0));
        let apart = (0..2).any(|k| {
            a.bbox_min[k] >= b.bbox_max[k] + expected_gap - 1e-6
                || b.bbox_min[k] >= a.bbox_max[k] + expected_gap - 1e-6
        });
        assert!(
            apart,
            "{expected_gap}: {:?}-{:?} / {:?}-{:?}",
            a.bbox_min, a.bbox_max, b.bbox_min, b.bbox_max
        );
        for f in &result.files {
            assert!(f.part.bbox_min[0] >= -1e-6 && f.part.bbox_max[0] <= 50.0 + 1e-6);
            assert!(f.part.bbox_min[1] >= -1e-6 && f.part.bbox_max[1] <= 50.0 + 1e-6);
        }
        // Preview and execution must use the same gap and placement.
        let preview = success(request(&dir, &path, "plan_fit", &spec, opts));
        assert_eq!(preview.plates, result.plates);
        assert_eq!(
            serde_json::to_value(&preview.plans).unwrap(),
            serde_json::to_value(&result.plans).unwrap()
        );
        let parts = preview.plans[0].plan["parts"].as_array().unwrap();
        let ys: Vec<f64> = parts
            .iter()
            .map(|p| p["placement"]["position"][1].as_f64().unwrap())
            .collect();
        assert!(
            (ys[0] - ys[1]).abs() >= 10.0 + expected_gap - 1e-6,
            "{ys:?}"
        );
        let mut bad = options();
        bad["partGapMm"] = json!(-1.0);
        assert!(matches!(
            request(&dir, &path, "plan_fit", &spec, bad),
            Message::Error { .. }
        ));
    }
}

#[test]
fn rotated_box_25_executes_planned_faces() {
    let dir = TestDir::new("fit-box-25");
    let path = dir.0.join("box.3mf");
    std::fs::write(&path, include_bytes!("../tests/fixtures/fit-fail-25.3mf")).unwrap();
    let mut spec = PrinterSpec::rect(
        "t",
        178.81044617816315,
        191.4545308765417,
        138.48586631238686,
    );
    spec.margin = 1.6458165059395025;
    let opts = json!({"orientation": "free", "bedRotation": "axisOnly", "cutMode": "axisAligned", "maxParts": 200});
    let result = success(request(&dir, &path, "fit_to_printer", &spec, opts));
    assert_parts(
        &dir,
        &result,
        637.4688081276674 * 82.89118646228421 * 207.26864382109972,
        &spec,
    );
}

#[test]
fn rotated_box_41_executes_planned_faces() {
    let dir = TestDir::new("fit-box-41");
    let path = dir.0.join("box.3mf");
    std::fs::write(&path, include_bytes!("../tests/fixtures/fit-fail-41.3mf")).unwrap();
    let mut spec = PrinterSpec::rect(
        "t",
        134.34000581654905,
        203.11129775168445,
        280.4928490436439,
    );
    spec.margin = 0.7285041329436742;
    let opts = json!({"orientation": "free", "bedRotation": "free", "cutMode": "arbitrary", "maxParts": 200});
    let result = success(request(&dir, &path, "fit_to_printer", &spec, opts));
    assert_parts(
        &dir,
        &result,
        494.3672202064336 * 361.3047509295993 * 222.42464202664107,
        &spec,
    );
}

#[test]
fn fit_preview_reads_obj() {
    let dir = TestDir::new("fit-obj");
    let path = dir.0.join("part.obj");
    std::fs::write(
        &path,
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n",
    )
    .unwrap();
    let message = request(&dir, &path, "plan_fit", &printer(), options());
    assert!(matches!(message, Message::Result { .. }), "{message:?}");
}
