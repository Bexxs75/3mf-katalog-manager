use super::*;
use splitter_3mf::Document;
use splitter_testkit::{broken, models, painted};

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
fn save(dir: &TestDir, mesh: &splitter_mesh::Mesh) -> std::path::PathBuf {
    let path = dir.0.join("input.3mf");
    // Use the engine's paint writer as from_meshes alone writes core attributes.
    let doc = Document::from_meshes(&[("Test", mesh)]).unwrap();
    let object = doc.build_objects().unwrap().remove(0);
    let part = project::split_part(&doc, &object, &project::from_shared(mesh.clone())).unwrap();
    let (doc, _) = splitter_3mf::split::apply_split(
        doc,
        &[part],
        &splitter_3mf::SplitOptions {
            drop_to_bed: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    path
}
fn load(path: &std::path::Path) -> crate::ops_mesh::Input {
    crate::ops_mesh::Input::read(
        path.to_str().unwrap(),
        DEFAULT_MAX_FILE_BYTES,
        &AtomicBool::new(false),
    )
    .unwrap()
}
fn output_mesh(dir: &TestDir) -> splitter_mesh::Mesh {
    let source = load(&dir.0.join("out/part-01.3mf"));
    source.mesh(&source.objects[0]).unwrap()
}

#[test]
fn check_and_repair_defects_without_touching_input() {
    for (i, mesh) in [broken::with_hole(), broken::with_duplicates()]
        .iter()
        .enumerate()
    {
        let dir = TestDir::new(&format!("b3-defect-{i}"));
        let path = save(&dir, mesh);
        let original = std::fs::read(&path).unwrap();
        let check = call("check_mesh", json!({"input": path})).unwrap();
        let report = &check["objects"][0]["report"];
        if i == 0 {
            assert!(!report["holes"].as_array().unwrap().is_empty());
        } else {
            assert_eq!(report["duplicate_faces"]["count"], 2);
        }
        assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        let result = call(
            "repair_mesh",
            json!({"input": path, "outputDir": dir.0.join("out"), "intersections": "keep"}),
        )
        .unwrap();
        assert_eq!(result["objects"][0]["assessment"]["watertight_after"], true);
        let mesh = output_mesh(&dir);
        splitter_testkit::assert_watertight(&mesh);
        splitter_testkit::assert_volume_close(&mesh, 1000.0, 1e-8);
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
}

#[test]
fn simplify_half_preserves_closed_coloured_surface_and_origin() {
    let dir = TestDir::new("b3-simplify");
    let mut mesh = models::cuboid_grid([20.0; 3], 8);
    mesh.tri_attr = mesh
        .triangles
        .iter()
        .enumerate()
        .map(|(i, _)| if i < 256 { 1 } else { 2 })
        .collect();
    let path = save(&dir, &mesh);
    let before = load(&path);
    let origin_before = splitter_3mf::origin::origin_parts(&before.doc)
        .unwrap()
        .remove(0)
        .record
        .unwrap();
    let result = call("simplify_mesh", json!({"input": path, "outputDir": dir.0.join("out"), "keepPercent": 50.0, "maxError": 0.01})).unwrap();
    let output = output_mesh(&dir);
    splitter_testkit::assert_watertight(&output);
    assert!(
        output.triangles.len() <= mesh.triangles.len() / 2 + 2,
        "{result}"
    );
    splitter_testkit::assert_volume_close(&output, mesh.signed_volume(), 1e-8);
    let expected = splitter_testkit::attr_areas(&mesh);
    let actual = splitter_testkit::attr_areas(&output);
    assert_eq!(actual.len(), expected.len());
    for (attr, area) in expected {
        assert!((actual[&attr] - area).abs() < 1e-6);
    }
    let after = load(&dir.0.join("out/part-01.3mf"));
    let origin_after = splitter_3mf::origin::origin_parts(&after.doc)
        .unwrap()
        .remove(0)
        .record
        .unwrap();
    assert_eq!(origin_before.model, origin_after.model);
    assert_eq!(origin_before.part, origin_after.part);
    assert_eq!(origin_before.transform, origin_after.transform);
    assert_ne!(origin_before.check, origin_after.check);
}

#[test]
fn repair_selected_object_keeps_other_objects_settings_and_colour() {
    let dir = TestDir::new("b3-selected");
    let path = save(&dir, &painted::cube_faces());
    let mut source = load(&path);
    source.doc.package.set(
        "Metadata/project_settings.config",
        br#"{"sentinel":42}"#.to_vec(),
    );
    source
        .doc
        .package
        .set("Auxiliaries/custom.bin", vec![1, 2, 3]);
    // Add a second object using a fresh document, then copy the settings and transform.
    let mesh = source.mesh(&source.objects[0]).unwrap();
    let mut doc =
        Document::from_meshes(&[("Selected", &mesh), ("Untouched", &models::cube(7.0))]).unwrap();
    doc.package.set(
        "Metadata/project_settings.config",
        br#"{"sentinel":42}"#.to_vec(),
    );
    doc.package.set("Auxiliaries/custom.bin", vec![1, 2, 3]);
    let ids: Vec<_> = doc
        .build_objects()
        .unwrap()
        .iter()
        .map(|o| o.object_id)
        .collect();
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    let result = call("repair_mesh", json!({"input": path, "object_id": ids[0], "outputDir": dir.0.join("out"), "intersections": "keep"})).unwrap();
    assert_eq!(result["objects"].as_array().unwrap().len(), 1);
    let after = load(&dir.0.join("out/part-01.3mf"));
    assert_eq!(after.objects.len(), 2);
    let unchanged = after
        .objects
        .iter()
        .find(|o| o.object_id == ids[1])
        .unwrap();
    splitter_testkit::assert_volume_close(&after.mesh(unchanged).unwrap(), 343.0, 1e-10);
    assert_eq!(
        after.doc.package.get("Auxiliaries/custom.bin"),
        Some([1u8, 2, 3].as_slice())
    );
    assert_eq!(
        after.doc.package.get("Metadata/project_settings.config"),
        Some(br#"{"sentinel":42}"#.as_slice())
    );
}

#[test]
fn stl_check_repair_and_argument_failures() {
    let dir = TestDir::new("b3-stl");
    let path = dir.0.join("broken.stl");
    write_stl(&path, &project::from_shared(broken::with_hole()));
    assert_eq!(
        call("check_mesh", json!({"input": path})).unwrap()["objects"][0]["report"]["watertight"],
        false
    );
    assert!(call("check_mesh", json!({"input": path, "objectId": 999})).is_err());
    assert!(call(
        "simplify_mesh",
        json!({"input": path, "outputDir": dir.0.join("out"), "keepPercent": -1})
    )
    .is_err());
    assert!(call(
        "repair_mesh",
        json!({"input": path, "outputDir": dir.0.join("out"), "minPartVolume": -1})
    )
    .is_err());
    call(
        "repair_mesh",
        json!({"input": path, "outputDir": dir.0.join("out"), "intersections": "keep"}),
    )
    .unwrap();
    splitter_testkit::assert_watertight(&output_mesh(&dir));
    assert!(call(
        "repair_mesh",
        json!({"input": path, "outputDir": dir.0.join("out")})
    )
    .is_err());
}

fn connector_args(dir: &TestDir) -> Value {
    let path = save(dir, &models::cube(30.0));
    let result = call("cut_plane", json!({"input": path, "outputDir": dir.0.join("out"), "planes": [{"origin": [0,0,15], "normal": [0,0,1]}]})).unwrap();
    let cut: splitter_protocol::CutPlaneResult = serde_json::from_value(result).unwrap();
    let a = &cut.parts[0];
    let b = &cut.parts[1];
    let inputs: Vec<_> = [a,b].iter().map(|p| json!({"input": dir.0.join("out").join(&p.file), "partId": p.part_id, "caps": p.caps})).collect();
    std::fs::create_dir(dir.0.join("connected")).unwrap();
    json!({"parts": inputs, "outputDir": dir.0.join("connected"), "pairs": [{"capA": a.caps[0].cap_id, "capB": b.caps[0].cap_id}],
        "spec": {"shape": "cuboid", "peg": "partial", "sizeMm": 4, "lengthMm": 4, "clearanceMm": 0}, "count": {"kind":"fixed", "count":1}})
}

#[cfg(feature = "manifold")]
#[test]
fn connector_takes_a_separate_axial_clearance() {
    let dir = TestDir::new("b3-connect-axial");
    let mut args = connector_args(&dir);
    args["spec"]["clearanceMm"] = json!(0.2);
    args["spec"]["axialClearanceMm"] = json!(0.6);
    call("add_connectors", args.clone()).unwrap();
    args["spec"]["axialClearanceMm"] = json!(-1);
    assert!(call("add_connectors", args).is_err());
}

#[test]
fn connector_validates_caps_space_and_depth() {
    let dir = TestDir::new("b3-connect-validation");
    let args = connector_args(&dir);
    let mut bad = args.clone();
    bad["pairs"][0]["capA"] = json!("missing");
    assert!(format!("{:?}", call("add_connectors", bad).unwrap_err()).contains("cap_not_found"));
    let mut bad = args.clone();
    bad["parts"][0]["caps"][0]["areaMm2"] = json!(111);
    assert!(
        format!("{:?}", call("add_connectors", bad).unwrap_err()).contains("cap_geometry_mismatch")
    );
    let mut bad = args.clone();
    bad["spec"]["sizeMm"] = json!(60);
    assert!(format!("{:?}", call("add_connectors", bad).unwrap_err())
        .contains("connector_face_too_small"));
    let mut bad = args.clone();
    bad["spec"]["lengthMm"] = json!(30);
    assert!(
        format!("{:?}", call("add_connectors", bad).unwrap_err()).contains("connector_collision")
    );
    let mut bad = args.clone();
    bad["pairs"][0]["positions"] = json!([{"pos": [0,0]}, {"pos": [0,0]}]);
    assert!(
        format!("{:?}", call("add_connectors", bad).unwrap_err()).contains("connector_collision")
    );
    #[cfg(not(feature = "manifold"))]
    assert!(
        format!("{:?}", call("add_connectors", args).unwrap_err()).contains("manifold_unavailable")
    );
    assert_eq!(
        std::fs::read_dir(dir.0.join("connected")).unwrap().count(),
        0
    );
}

#[test]
fn cancelled_mesh_jobs_create_nothing() {
    let dir = TestDir::new("b3-cancel");
    let path = save(&dir, &models::cube(10.0));
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(Vec::<u8>::new()))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 1,
        stage: "read",
        last: None,
    };
    let cancel = AtomicBool::new(true);
    let args = serde_json::from_value(
        json!({"input":path, "outputDir":dir.0.join("out"), "intersections":"keep"}),
    )
    .unwrap();
    assert_eq!(
        crate::ops_repair_mesh::run(args, DEFAULT_MAX_FILE_BYTES, &cancel, &mut progress)
            .unwrap_err()
            .code,
        ErrorKind::Cancelled
    );
    assert!(crate::ops_mesh::write_files(
        dir.0.join("out").to_str().unwrap(),
        &[vec![1, 2]],
        &cancel,
        &mut progress
    )
    .is_err());
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
}

#[cfg(feature = "manifold")]
#[test]
fn manifold_connectors_on_i2a_cut_partial_and_body_volume_balance() {
    for peg in ["partial", "body"] {
        let dir = TestDir::new(&format!("b3-manifold-{peg}"));
        let mut args = connector_args(&dir);
        args["spec"]["peg"] = json!(peg);
        // Exercise the manual plane-coordinate route as well.
        args["pairs"][0]["positions"] = json!([{"pos":[0,0]}]);
        let result = call("add_connectors", args).unwrap();
        let parts = result["parts"].as_array().unwrap();
        assert_eq!(parts.len(), if peg == "body" { 3 } else { 2 });
        let expected = if peg == "body" {
            vec![13500.0 - 64.0, 13500.0 - 64.0, 128.0]
        } else {
            vec![13500.0 + 64.0, 13500.0 - 64.0]
        };
        for (part, volume) in parts.iter().zip(expected) {
            assert_eq!(part["watertight"], true);
            assert!((part["volumeMm3"].as_f64().unwrap() - volume).abs() < 1e-4);
            let source = load(&dir.0.join("connected").join(part["file"].as_str().unwrap()));
            assert_eq!(source.objects.len(), 1);
            splitter_testkit::assert_watertight(&source.mesh(&source.objects[0]).unwrap());
            assert!(splitter_3mf::origin::origin_parts(&source.doc).unwrap()[0]
                .record
                .is_some());
        }
    }
}

#[cfg(feature = "manifold")]
#[test]
fn manifold_repair_union_assessment() {
    let dir = TestDir::new("b3-manifold-repair");
    let mut b = models::cube(10.0);
    b.translate([5.0, 4.0, 3.0]);
    let path = save(&dir, &splitter_mesh::merge(&[models::cube(10.0), b]));
    let result = call(
        "repair_mesh",
        json!({"input": path, "outputDir":dir.0.join("out")}),
    )
    .unwrap();
    assert_eq!(result["objects"][0]["assessment"]["watertight_after"], true);
    splitter_testkit::assert_volume_close(&output_mesh(&dir), 1790.0, 1e-6);
}

#[test]
fn output_cleanup_after_late_cancel_and_write_conflict() {
    struct Trigger {
        cancel: Arc<AtomicBool>,
        conflict: Option<std::path::PathBuf>,
    }
    impl Write for Trigger {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if let Some(path) = self.conflict.take() {
                std::fs::write(path, b"foreign")?;
            } else {
                self.cancel.store(true, Ordering::Relaxed);
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    for conflict in [false, true] {
        let dir = TestDir::new(&format!("b3-rollback-{conflict}"));
        let cancel = Arc::new(AtomicBool::new(false));
        let out = Out {
            writer: Arc::new(Mutex::new(Box::new(Trigger {
                cancel: Arc::clone(&cancel),
                conflict: conflict.then(|| dir.0.join("out/part-02.3mf")),
            }))),
            broken: Arc::new(AtomicBool::new(false)),
        };
        let mut progress = ProgressSink {
            out: &out,
            id: 1,
            stage: "write",
            last: None,
        };
        let error = crate::ops_mesh::write_files(
            dir.0.join("out").to_str().unwrap(),
            &[vec![1, 2], vec![3, 4]],
            &cancel,
            &mut progress,
        )
        .unwrap_err();
        assert!(!dir.0.join("out/part-01.3mf").exists());
        if conflict {
            assert_eq!(
                std::fs::read(dir.0.join("out/part-02.3mf")).unwrap(),
                b"foreign"
            );
        } else {
            assert_eq!(error.code, ErrorKind::Cancelled);
            assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        }
    }
}

#[test]
fn repair_preserves_painted_face_areas() {
    let dir = TestDir::new("b3-repair-colours");
    let mesh = painted::cube_faces();
    let path = save(&dir, &mesh);
    call(
        "repair_mesh",
        json!({"input":path,"outputDir":dir.0.join("out")}),
    )
    .unwrap();
    let result = output_mesh(&dir);
    assert_eq!(
        splitter_testkit::attr_areas(&mesh),
        splitter_testkit::attr_areas(&result)
    );
}

#[cfg(not(feature = "manifold"))]
#[test]
fn repair_never_hides_missing_manifold_with_voxels() {
    let dir = TestDir::new("b3-no-union");
    let mut b = models::cube(10.0);
    b.translate([5.0, 4.0, 3.0]);
    let path = save(&dir, &splitter_mesh::merge(&[models::cube(10.0), b]));
    let error = call(
        "repair_mesh",
        json!({"input":path,"outputDir":dir.0.join("out")}),
    )
    .unwrap_err();
    assert_eq!(error.detail.as_deref(), Some("manifold_unavailable"));
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
}
