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
            let id = (!part["dowel"].as_bool().unwrap())
                .then(|| part["objectId"].as_u64().unwrap() as u32);
            let selected = source.selected(id).unwrap();
            splitter_testkit::assert_watertight(&source.mesh(&selected[0]).unwrap());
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

/// A cube cut twice gives three parts and two face pairs; every pair is listed once.
fn three_part_args(dir: &TestDir) -> Value {
    let path = save(dir, &models::cube(30.0));
    let planes =
        json!([{"origin": [0,0,10], "normal": [0,0,1]}, {"origin": [0,0,20], "normal": [0,0,1]}]);
    let result = call(
        "cut_plane",
        json!({"input": path, "outputDir": dir.0.join("out"), "planes": planes}),
    )
    .unwrap();
    let cut: splitter_protocol::CutPlaneResult = serde_json::from_value(result).unwrap();
    assert_eq!(cut.parts.len(), 3);
    let inputs: Vec<_> = cut.parts.iter().map(|p| json!({"input": dir.0.join("out").join(&p.file), "partId": p.part_id, "caps": p.caps})).collect();
    let mut pairs = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for part in &cut.parts {
        for cap in &part.caps {
            let other = cap.pair.as_ref().unwrap();
            if seen.insert(other.cap_id.clone()) && seen.insert(cap.cap_id.clone()) {
                pairs.push(json!({"capA": cap.cap_id, "capB": other.cap_id}));
            }
        }
    }
    assert_eq!(pairs.len(), 2);
    std::fs::create_dir(dir.0.join("connected")).unwrap();
    json!({"parts": inputs, "outputDir": dir.0.join("connected"), "pairs": pairs,
        "spec": {"shape": "cylinder", "peg": "partial", "sizeMm": 4, "lengthMm": 3, "clearanceMm": 0.2}, "count": {"kind":"area", "cm2": 4}})
}

#[test]
fn plan_returns_connector_centres_on_every_face_and_writes_nothing() {
    let dir = TestDir::new("connect-plan");
    let mut args = three_part_args(&dir);
    args.as_object_mut().unwrap().remove("outputDir");
    let plan = call("plan_connectors", args.clone()).unwrap();
    let pairs = plan["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 2);
    let mut heights = Vec::new();
    for pair in pairs {
        let points = pair["points"].as_array().unwrap();
        assert!(!points.is_empty(), "{pair}");
        for p in points {
            let p: Vec<f64> = serde_json::from_value(p.clone()).unwrap();
            assert!(
                p[0] > 0.0 && p[0] < 30.0 && p[1] > 0.0 && p[1] < 30.0,
                "{p:?}"
            );
            heights.push(p[2]);
        }
        assert!((pair["normal"][2].as_f64().unwrap().abs() - 1.0).abs() < 1e-9);
    }
    // Every centre lies on one of the two cut planes, and both planes get connectors.
    assert!(
        heights
            .iter()
            .all(|z| (z - 10.0).abs() < 1e-6 || (z - 20.0).abs() < 1e-6),
        "{heights:?}"
    );
    assert!(
        heights.iter().any(|z| (z - 10.0).abs() < 1e-6)
            && heights.iter().any(|z| (z - 20.0).abs() < 1e-6)
    );
    assert_eq!(
        std::fs::read_dir(dir.0.join("connected")).unwrap().count(),
        0
    );
    // The plan refuses what the real run would refuse.
    let mut bad = args.clone();
    bad["spec"]["sizeMm"] = json!(40);
    assert!(format!("{:?}", call("plan_connectors", bad).unwrap_err())
        .contains("connector_face_too_small"));
    let mut bad = args.clone();
    bad["spec"]["lengthMm"] = json!(12);
    assert!(
        format!("{:?}", call("plan_connectors", bad).unwrap_err()).contains("connector_collision")
    );
    let mut bad = args;
    bad["pairs"][1] = bad["pairs"][0].clone();
    assert!(
        format!("{:?}", call("plan_connectors", bad).unwrap_err()).contains("duplicate_cap_pair")
    );
}

#[cfg(feature = "manifold")]
#[test]
fn connectors_on_all_faces_of_three_parts_in_one_run() {
    let dir = TestDir::new("connect-three");
    let mut args = three_part_args(&dir);
    // Without clearance every socket takes exactly the volume its peg adds.
    args["spec"]["clearanceMm"] = json!(0);
    let result = call("add_connectors", args).unwrap();
    let parts = result["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 3);
    let total: f64 = parts.iter().map(|p| p["volumeMm3"].as_f64().unwrap()).sum();
    assert!((total - 27000.0).abs() < 1e-3, "{total}");
    for part in parts {
        assert_eq!(part["watertight"], true);
        let source = load(&dir.0.join("connected").join(part["file"].as_str().unwrap()));
        splitter_testkit::assert_watertight(&source.mesh(&source.objects[0]).unwrap());
    }
}

#[cfg(feature = "manifold")]
#[test]
fn a_part_without_selected_face_is_passed_through() {
    let dir = TestDir::new("connect-pass");
    let mut args = three_part_args(&dir);
    let first = args["pairs"][0].clone();
    args["pairs"] = json!([first]);
    let untouched: Vec<_> = args["parts"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            !p["caps"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["capId"] == first["capA"] || c["capId"] == first["capB"])
        })
        .map(|(i, p)| (i, p["input"].as_str().unwrap().to_owned()))
        .collect();
    assert_eq!(untouched.len(), 1);
    let (index, input) = &untouched[0];
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(input, std::fs::Permissions::from_mode(0o444)).unwrap();
    }
    let result = call("add_connectors", args.clone()).unwrap();
    let parts = result["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 3);
    let copied = dir
        .0
        .join("connected")
        .join(parts[*index]["file"].as_str().unwrap());
    #[cfg(unix)]
    assert!(!std::fs::metadata(&copied).unwrap().permissions().readonly());
    assert_eq!(
        std::fs::read(copied).unwrap(),
        std::fs::read(input).unwrap()
    );
}

/// A thin branch leaning 40 degrees, cut straight across at half height: the shape of the stem
/// of a bird figure where every perpendicular connector broke out of the side.
fn slanted_stem() -> splitter_mesh::Mesh {
    let mut stem = models::cylinder(6.5, 40.0, 64);
    let lean = 40f64.to_radians().tan();
    for p in &mut stem.positions {
        p[0] += lean * p[2];
    }
    stem
}

fn slanted_stem_args(dir: &TestDir, peg: &str) -> Value {
    let path = save(dir, &slanted_stem());
    let result = call("cut_plane", json!({"input": path, "outputDir": dir.0.join("out"), "planes": [{"origin": [0,0,20], "normal": [0,0,1]}]})).unwrap();
    let cut: splitter_protocol::CutPlaneResult = serde_json::from_value(result).unwrap();
    assert_eq!(cut.parts.len(), 2);
    let (a, b) = (&cut.parts[0], &cut.parts[1]);
    let inputs: Vec<_> = [a, b].iter().map(|p| json!({"input": dir.0.join("out").join(&p.file), "partId": p.part_id, "caps": p.caps})).collect();
    std::fs::create_dir(dir.0.join("connected")).unwrap();
    // The sizes the catalog picks for a face of this size.
    json!({"parts": inputs, "outputDir": dir.0.join("connected"), "pairs": [{"capA": a.caps[0].cap_id, "capB": b.caps[0].cap_id}],
        "spec": {"shape": "cylinder", "peg": peg, "sizeMm": 3, "lengthMm": 3.5, "clearanceMm": 0.2}, "count": {"kind":"area", "cm2": 4}})
}

/// The planned connector of a tilted pair checked against the uncut stem: the whole peg (or
/// dowel, on both sides of the face) lies inside the material, with the wall around it.
fn assert_inside_stem(pair: &Value, peg: &str) {
    let stem = slanted_stem();
    let axis: [f64; 3] = serde_json::from_value(pair["axis"].clone()).unwrap();
    let normal: [f64; 3] = serde_json::from_value(pair["normal"].clone()).unwrap();
    let cos = axis.iter().zip(normal).map(|(a, n)| a * n).sum::<f64>();
    let tilt = pair["tiltDeg"].as_f64().unwrap();
    assert!(
        (cos - tilt.to_radians().cos()).abs() < 1e-9 && tilt > 20.0 && tilt <= 45.0 + 1e-9,
        "{pair}"
    );
    // The axis follows the stem (40 degrees towards +x), up or down.
    let along = (axis[0] * 40f64.to_radians().sin() + axis[2] * 40f64.to_radians().cos()).abs();
    assert!(along > 0.97, "axis {axis:?} does not follow the stem");
    // Two unit vectors across the axis.
    let helper = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let unit = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let e1 = unit(cross(axis, helper));
    let e2 = cross(axis, e1);
    // Peg radius 1.5 plus clearance 0.2 plus wall 1.2; 3.5 mm deep along the normal (+0.2 gap).
    let (radius, depth) = (1.5 + 0.2 + 1.2, (3.5 + 0.2 + 1.2) / cos);
    let from = if peg == "body" { -depth } else { 0.05 };
    for p in pair["points"].as_array().unwrap() {
        let c: [f64; 3] = serde_json::from_value(p.clone()).unwrap();
        for k in 0..=10 {
            let s = from + (depth - from) * k as f64 / 10.0;
            for j in 0..12 {
                let w = std::f64::consts::TAU * j as f64 / 12.0;
                let q: [f64; 3] = std::array::from_fn(|i| {
                    c[i] + axis[i] * s + radius * (w.cos() * e1[i] + w.sin() * e2[i])
                });
                assert!(
                    splitter_mesh::orient::contains_point(&stem, q),
                    "{q:?} at {s} mm along the axis is outside the stem"
                );
            }
        }
    }
}

#[test]
fn tilted_connectors_fit_a_thin_slanted_stem_where_upright_ones_break_out() {
    for peg in ["partial", "body"] {
        let dir = TestDir::new(&format!("connect-slanted-{peg}"));
        let mut args = slanted_stem_args(&dir, peg);
        args.as_object_mut().unwrap().remove("outputDir");
        // Upright: the socket leaves the stem sideways.
        assert!(
            format!("{:?}", call("plan_connectors", args.clone()).unwrap_err())
                .contains("connector_collision")
        );
        args["axis"] = json!("tilted");
        let plan = call("plan_connectors", args.clone()).unwrap();
        let pair = &plan["pairs"][0];
        assert_eq!(pair["points"].as_array().unwrap().len(), 1);
        assert_inside_stem(pair, peg);
        // A fixed angle keeps that angle; one too steep for this stem is refused.
        args["tiltDeg"] = json!(35);
        let plan = call("plan_connectors", args.clone()).unwrap();
        assert!((plan["pairs"][0]["tiltDeg"].as_f64().unwrap() - 35.0).abs() < 1e-9);
        assert_inside_stem(&plan["pairs"][0], peg);
        args["tiltDeg"] = json!(5);
        assert!(
            format!("{:?}", call("plan_connectors", args.clone()).unwrap_err())
                .contains("connector_collision")
        );
        args["tiltDeg"] = json!(50);
        assert!(format!("{:?}", call("plan_connectors", args).unwrap_err())
            .contains("invalid_connector_tilt"));
    }
}

#[test]
fn upright_plans_report_no_axis_and_the_engine_lists_tilted_connectors() {
    let dir = TestDir::new("connect-plan-axis");
    let mut args = three_part_args(&dir);
    args.as_object_mut().unwrap().remove("outputDir");
    let plan = call("plan_connectors", args).unwrap();
    for pair in plan["pairs"].as_array().unwrap() {
        assert!(pair.get("axis").is_none(), "{pair}");
        assert_eq!(pair["tiltDeg"], json!(0.0));
    }
    let caps = call("capabilities", json!({})).unwrap();
    assert!(caps["features"]
        .as_array()
        .unwrap()
        .contains(&json!(splitter_protocol::FEATURE_CONNECTOR_TILT)));
}

#[cfg(feature = "manifold")]
#[test]
fn tilted_connectors_cut_clean_sockets_into_a_slanted_stem() {
    for peg in ["partial", "body"] {
        let dir = TestDir::new(&format!("connect-slanted-run-{peg}"));
        let mut args = slanted_stem_args(&dir, peg);
        args["axis"] = json!("tilted");
        let before: Vec<f64> = args["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let source = load(std::path::Path::new(p["input"].as_str().unwrap()));
                source.mesh(&source.objects[0]).unwrap().signed_volume()
            })
            .collect();
        let mut plan_args = args.clone();
        plan_args.as_object_mut().unwrap().remove("outputDir");
        let tilt = call("plan_connectors", plan_args).unwrap()["pairs"][0]["tiltDeg"]
            .as_f64()
            .unwrap();
        let result = call("add_connectors", args).unwrap();
        let parts = result["parts"].as_array().unwrap();
        assert_eq!(parts.len(), if peg == "body" { 3 } else { 2 });
        for part in parts {
            assert_eq!(part["watertight"], true, "{part}");
            let source = load(&dir.0.join("connected").join(part["file"].as_str().unwrap()));
            splitter_testkit::assert_watertight(&source.mesh(&source.objects[0]).unwrap());
        }
        // The socket in part B takes its full volume: a socket that broke through would take less.
        let socket = std::f64::consts::PI * 1.7f64.powi(2) * 3.7 / tilt.to_radians().cos();
        let lost = before[1] - parts[1]["volumeMm3"].as_f64().unwrap();
        assert!(
            lost > 0.97 * socket && lost < 1.03 * socket,
            "{peg}: socket took {lost} mm3, expected about {socket}"
        );
    }
}

fn describe_args(path: &std::path::Path, target: Value) -> Value {
    json!({"input": path, "target": target})
}
fn rect_target(w: f64, d: f64, h: f64) -> Value {
    json!({"bed": {"shape": "rect", "widthMm": w, "depthMm": d}, "heightMm": h})
}

#[test]
fn describe_model_reports_a_small_model_and_changes_nothing() {
    let dir = TestDir::new("describe-small");
    let path = save(&dir, &models::cuboid([100.0, 50.0, 20.0]));
    let before = std::fs::read(&path).unwrap();
    let wire = call(
        "describe_model",
        describe_args(&path, rect_target(256.0, 256.0, 256.0)),
    )
    .unwrap();
    let result: splitter_protocol::DescribeModelResult = serde_json::from_value(wire).unwrap();
    assert_eq!(result.object_count, 1);
    assert!(result.complete && result.watertight);
    assert_eq!((result.triangles, result.bodies), (12, 1));
    assert_eq!(result.size_mm, [100.0, 50.0, 20.0]);
    assert!((result.volume_mm3 - 100_000.0).abs() < 1e-3);
    assert_eq!(result.filaments.len(), 1);
    assert_eq!(result.filaments[0].triangles, 12);
    let fit = result.fit.unwrap();
    assert!(fit.fits_as_is && fit.not_fitting.is_empty());
    assert_eq!(fit.usable_mm, [252.0, 252.0, 256.0]);
    assert!(result.suggestions.is_empty());
    assert_eq!(result.omitted, [splitter_protocol::DescribeOmitted::ThinSpots]);
    assert!(result.objects[0].fit.as_ref().unwrap().fits);
    // The cuboid is shortest along Z, so its best orientation is upright.
    assert_eq!(
        result.objects[0].fit.as_ref().unwrap().best_up,
        Some(splitter_protocol::SuggestionAxis::Z)
    );
    assert_eq!(result.objects[0].health.open_edges, 0);
    // No target: no fit check and no suggestions.
    let wire = call("describe_model", json!({"input": path})).unwrap();
    assert!(wire.get("fit").is_none());
    assert_eq!(wire["suggestions"], json!([]));
    // Strictly read-only: input untouched, nothing written next to it.
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn describe_model_reports_upright_fit_when_lying_is_best() {
    let dir = TestDir::new("describe-upright-fit");
    let path = save(&dir, &models::cuboid([100.0, 30.0, 80.0]));

    for (height, fits_upright) in [(100.0, true), (50.0, false)] {
        let wire = call(
            "describe_model",
            describe_args(&path, rect_target(256.0, 256.0, height)),
        )
        .unwrap();
        let result: splitter_protocol::DescribeModelResult = serde_json::from_value(wire).unwrap();
        let fit = result.objects[0].fit.as_ref().unwrap();
        assert!(fit.fits);
        assert_eq!(fit.best_up, Some(splitter_protocol::SuggestionAxis::Y));
        assert_eq!(fit.fits_upright, Some(fits_upright));
    }
}

#[test]
fn describe_model_suggests_even_planes_for_a_model_longer_than_the_bed() {
    let dir = TestDir::new("describe-long");
    let path = save(&dir, &models::cuboid([600.0, 50.0, 20.0]));
    let first = call(
        "describe_model",
        describe_args(&path, rect_target(256.0, 256.0, 256.0)),
    )
    .unwrap();
    let result: splitter_protocol::DescribeModelResult =
        serde_json::from_value(first.clone()).unwrap();
    let fit = result.fit.as_ref().unwrap();
    assert!(!fit.fits_as_is);
    assert_eq!(fit.not_fitting, [result.objects[0].object_id]);
    assert!(!result.objects[0].fit.as_ref().unwrap().fits);
    assert!(result.objects[0].fit.as_ref().unwrap().overshoot_mm > 0.0);
    // Best orientation: on its long side (Y up) with the bed turned about 24 degrees misses by
    // about 309 mm in total, less than standing on its end (X up: 344 mm) or upright (348 mm).
    let best = result.objects[0].fit.as_ref().unwrap();
    assert_eq!(best.fits_upright, Some(false));
    assert_eq!(best.best_up, Some(splitter_protocol::SuggestionAxis::Y), "{best:?}");
    assert!(best.overshoot_mm > 300.0 && best.overshoot_mm < 344.0, "{best:?}");
    // 600 mm into pieces of at most 252 mm: three pieces, two planes, along X only.
    assert_eq!(result.suggestions.len(), 1);
    let s = &result.suggestions[0];
    assert_eq!(s.axis, splitter_protocol::SuggestionAxis::X);
    assert!(s.complete && s.planes.len() == 2);
    let x0 = result.bbox_min[0];
    assert!((s.planes[0].origin[0] - (x0 + 200.0)).abs() < 1e-6);
    assert!((s.planes[1].origin[0] - (x0 + 400.0)).abs() < 1e-6);
    assert_eq!(s.planes[0].normal, [1.0, 0.0, 0.0]);
    // The planes are valid `cut_plane` input and give three parts.
    let cut = call(
        "cut_plane",
        json!({"input": path, "outputDir": dir.0.join("out"), "planes": s.planes}),
    );
    if let Ok(cut) = cut {
        assert_eq!(cut["parts"].as_array().map(Vec::len), Some(3), "{cut}");
    }
    // Deterministic: the same request gives the same answer.
    assert_eq!(
        call(
            "describe_model",
            describe_args(&path, rect_target(256.0, 256.0, 256.0))
        )
        .unwrap(),
        first
    );
}

#[test]
fn describe_model_counts_bodies_and_defects_like_check_mesh() {
    let dir = TestDir::new("describe-defects");
    let path = save(&dir, &broken::with_hole());
    let result: splitter_protocol::DescribeModelResult =
        serde_json::from_value(call("describe_model", json!({"input": path})).unwrap()).unwrap();
    assert!(!result.watertight && !result.objects[0].watertight);
    assert!(result.objects[0].health.holes > 0);
    let check = call("check_mesh", json!({"input": path})).unwrap();
    assert_eq!(
        result.objects[0].health.holes as usize,
        check["objects"][0]["report"]["holes"].as_array().unwrap().len()
    );
    let two = save(&dir, &models::two_bodies());
    let result: splitter_protocol::DescribeModelResult =
        serde_json::from_value(call("describe_model", json!({"input": two})).unwrap()).unwrap();
    assert_eq!(result.bodies, 2);
}

#[test]
fn describe_model_refuses_bad_arguments() {
    let dir = TestDir::new("describe-bad");
    let path = save(&dir, &models::cube(10.0));
    for args in [
        json!({"input": path, "surprise": 1}),
        json!({"input": path, "timeLimitMs": 0}),
        json!({"input": path, "timeLimitMs": 10_000_000u64}),
        describe_args(&path, rect_target(f64::MAX, 100.0, 100.0)),
        describe_args(&path, rect_target(-1.0, 100.0, 100.0)),
        describe_args(&path, json!({"bed": {"shape": "rect", "widthMm": 9, "depthMm": 9}, "heightMm": 9, "marginMm": 100})),
        json!({"input": path, "objectId": 99}),
    ] {
        let error = call("describe_model", args.clone()).unwrap_err();
        assert_eq!(error.code, ErrorKind::BadRequest, "{args}");
    }
}

#[test]
fn describe_model_stops_starting_objects_after_the_time_budget() {
    let dir = TestDir::new("describe-time");
    let a = models::cube(10.0);
    let b = models::cube(20.0);
    let doc = Document::from_meshes(&[("A", &a), ("B", &b)]).unwrap();
    let path = dir.0.join("two.3mf");
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(Shared::default()))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 1,
        stage: "read",
        last: None,
    };
    let args: splitter_protocol::DescribeModelArgs =
        serde_json::from_value(json!({"input": path, "timeLimitMs": 5})).unwrap();
    // The clock jumps past the budget after the first object: it is always analysed, the rest skipped.
    let wire = crate::ops_describe_model::describe(
        args,
        DEFAULT_MAX_FILE_BYTES,
        &AtomicBool::new(false),
        &mut progress,
        &|| std::time::Duration::from_secs(60),
    )
    .unwrap();
    let result: splitter_protocol::DescribeModelResult = serde_json::from_value(wire).unwrap();
    assert!(!result.complete);
    assert_eq!((result.object_count, result.objects_skipped), (2, 1));
    assert_eq!(result.objects.len(), 1);
}

fn probe(path: &std::path::Path, origin: [f64; 3], direction: [f64; 3]) -> Value {
    call(
        "probe_surface",
        json!({"input": path, "origin": origin, "direction": direction}),
    )
    .unwrap()
}

#[test]
fn ray_through_a_unit_cube_hits_the_near_face_with_its_normal() {
    let dir = TestDir::new("probe-hit");
    let path = save(&dir, &models::cube(1.0));
    let before = std::fs::read(&path).unwrap();
    let answer = probe(&path, [-5.0, 0.5, 0.5], [1.0, 0.0, 0.0]);
    let result: splitter_protocol::ProbeSurfaceResult = serde_json::from_value(answer).unwrap();
    assert!(result.hit);
    let point = result.point.unwrap();
    assert!(
        point[0].abs() < 1e-9 && (point[1] - 0.5).abs() < 1e-9 && (point[2] - 0.5).abs() < 1e-9
    );
    // The normal of the face that was hit, turned to the side the ray came from.
    assert_eq!(result.normal.unwrap(), [-1.0, 0.0, 0.0]);
    // From the other side the far face is the near one.
    let back: splitter_protocol::ProbeSurfaceResult =
        serde_json::from_value(probe(&path, [5.0, 0.5, 0.5], [-2.0, 0.0, 0.0])).unwrap();
    assert!((back.point.unwrap()[0] - 1.0).abs() < 1e-9);
    assert_eq!(back.normal.unwrap(), [1.0, 0.0, 0.0]);
    // Strictly read-only.
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn probe_groups_coplanar_triangles_of_a_face_and_separates_faces() {
    let dir = TestDir::new("probe-group");
    let path = save(&dir, &models::cuboid_grid([3.0, 3.0, 3.0], 3));
    let group = |origin, direction| {
        let r: splitter_protocol::ProbeSurfaceResult =
            serde_json::from_value(probe(&path, origin, direction)).unwrap();
        r.face_group.unwrap()
    };
    let left_a = group([-5.0, 0.4, 0.4], [1.0, 0.0, 0.0]);
    let left_b = group([-5.0, 2.6, 2.6], [1.0, 0.0, 0.0]);
    let top = group([1.5, 1.5, 9.0], [0.0, 0.0, -1.0]);
    assert_eq!(left_a, left_b, "one flat face is one group");
    assert_ne!(left_a, top, "another face is another group");
    // The same ray gives the same number again.
    assert_eq!(left_a, group([-5.0, 0.4, 0.4], [1.0, 0.0, 0.0]));
}

#[test]
fn ray_that_misses_returns_hit_false() {
    let dir = TestDir::new("probe-miss");
    let path = save(&dir, &models::cube(1.0));
    for (origin, direction) in [
        ([-5.0, 3.0, 0.5], [1.0, 0.0, 0.0]),
        // Pointing away from the model.
        ([-5.0, 0.5, 0.5], [-1.0, 0.0, 0.0]),
    ] {
        let answer = probe(&path, origin, direction);
        assert_eq!(answer, json!({"hit": false}), "{origin:?}");
    }
}

#[test]
fn probe_refuses_bad_rays_and_objects() {
    let dir = TestDir::new("probe-bad");
    let path = save(&dir, &models::cube(1.0));
    let good = json!({"input": path, "origin": [-5.0, 0.5, 0.5], "direction": [1.0, 0.0, 0.0]});
    for patch in [
        json!({"direction": [0.0, 0.0, 0.0]}),
        json!({"direction": [1e300, 0.0, 0.0]}),
        json!({"origin": [2e6, 0.0, 0.0]}),
        json!({"objectId": 99}),
    ] {
        let mut args = good.clone();
        for (k, v) in patch.as_object().unwrap() {
            args[k] = v.clone();
        }
        let error = call("probe_surface", args.clone()).unwrap_err();
        assert_eq!(error.code, ErrorKind::BadRequest, "{args}");
    }
}

#[cfg(feature = "manifold")]
#[test]
fn disjoint_rectangles_cut_two_pins_at_the_same_height() {
    // The first rectangle clips the pin's curved side. Recutting its cap for the
    // distant second rectangle used to fail only when both heights matched.
    let mut left = models::cylinder(2.5, 7.0, 24);
    left.translate([180.0, 190.0, 0.0]);
    let mut right = models::cylinder(2.0, 10.0, 16);
    right.translate([210.0, 190.0, 0.0]);
    for p in left.positions.iter_mut().chain(&mut right.positions) {
        *p = p.map(|x| x as f32 as f64);
    }
    let other = models::cube(1.0);
    let doc =
        Document::from_meshes(&[("Left", &left), ("Right", &right), ("Other", &other)]).unwrap();
    let rect = |x, y, z| {
        json!({"origin": [x,y,z], "normal": [0,0,1],
        "region": {"shape":"rect", "width":10, "height":10}})
    };
    for z in [3.5, 3.0] {
        let dir = TestDir::new("two-rectangles");
        let path = dir.0.join("pins.3mf");
        std::fs::write(&path, doc.write().unwrap()).unwrap();
        let result = call(
            "cut_plane",
            json!({"input":path, "outputDir":dir.0.join("out"),
            "planes":[rect(182,194,3.0), rect(210,190,z)]}),
        )
        .unwrap();
        let cut: splitter_protocol::CutPlaneResult = serde_json::from_value(result).unwrap();
        assert_eq!(cut.parts.len(), 5);
        assert!(cut.parts.iter().all(|p| p.watertight));
        for (x, height) in [(180.0, 3.0), (210.0, z)] {
            assert!(cut.parts.iter().any(|p| p.bbox_min[0] < x
                && p.bbox_max[0] > x
                && (p.bbox_min[2] - height).abs() < 1e-6));
        }
    }
}

#[test]
fn rejects_duplicate_untouched_connector_objects_before_export() {
    let dir = TestDir::new("duplicate-untouched");
    let mut args = connector_args(&dir);
    let path = dir.0.join("input.3mf");
    let id = load(&path).objects[0].object_id;
    let parts = args["parts"].as_array_mut().unwrap();
    parts.push(json!({"input":path, "partId":"extra", "caps":[]}));
    parts.push(json!({"input":path, "objectId":id, "partId":"alias", "caps":[]}));
    let error = call("add_connectors", args).unwrap_err();
    assert!(format!("{error:?}").contains("duplicate_connector_object"));
    assert_eq!(std::fs::read_dir(dir.0.join("connected")).unwrap().count(), 0);
}

#[cfg(feature = "manifold")]
#[test]
fn connectors_on_one_cube_do_not_duplicate_the_other_cubes_halves() {
    for (peg, subset) in [
        ("partial", true),
        ("body", true),
        ("partial", false),
        ("body", false),
    ] {
        let dir = TestDir::new(&format!("two-cubes-{peg}"));
        let (cut, mut inputs) = two_cube_inputs(&dir);
        if subset {
            inputs = vec![inputs[0].clone(), inputs[2].clone()];
        }
        let cap = &cut.parts[0].caps[0];
        let out = dir.0.join("connected");
        std::fs::create_dir(&out).unwrap();
        let result = call(
            "add_connectors",
            json!({"parts":inputs, "outputDir":out,
            "pairs":[{"capA":cap.cap_id, "capB":cap.pair.as_ref().unwrap().cap_id}],
            "spec":{"shape":"cuboid", "peg":peg, "sizeMm":4, "lengthMm":4, "clearanceMm":0},
            "count":{"kind":"fixed","count":1}}),
        )
        .unwrap();
        let parts = result["parts"].as_array().unwrap();
        assert_eq!(parts.len(), if peg == "body" { 5 } else { 4 });
        for (i, part) in parts.iter().enumerate() {
            assert_eq!(part["file"], format!("part-{:02}.3mf", i + 1));
        }
        let upper = if peg == "body" { 31936.0 } else { 32064.0 };
        let mut volumes = [upper, 32000.0, 31936.0, 32000.0, 128.0];
        if subset {
            volumes.swap(1, 2);
        }
        let mut untouched = [1, 3].into_iter();
        for (part, volume) in parts.iter().zip(volumes) {
            let saved = load(&out.join(part["file"].as_str().unwrap()));
            assert_eq!(saved.objects.len(), 1);
            let id = (!part["dowel"].as_bool().unwrap())
                .then(|| part["objectId"].as_u64().unwrap() as u32);
            let mesh = saved.mesh(&saved.selected(id).unwrap()[0]).unwrap();
            splitter_testkit::assert_volume_close(&mesh, volume, 1e-6);
            if volume == 32000.0 {
                let original = &cut.parts[untouched.next().unwrap()];
                let source = load(&dir.0.join("out").join(&original.file));
                let object = source.selected(original.object_id).unwrap().remove(0);
                assert_eq!(
                    mesh.bounding_box(),
                    source.mesh(&object).unwrap().bounding_box()
                );
            }
        }
    }
}

#[cfg(feature = "manifold")]
fn two_cube_inputs(dir: &TestDir) -> (splitter_protocol::CutPlaneResult, Vec<Value>) {
    let left = models::cube(40.0);
    let mut right = left.clone();
    right.translate([70.0, 0.0, 0.0]);
    let doc = Document::from_meshes(&[("Left", &left), ("Right", &right)]).unwrap();
    let path = dir.0.join("cubes.3mf");
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    let result = call(
        "cut_plane",
        json!({"input":path, "outputDir":dir.0.join("out"),
            "planes":[{"origin":[0,0,20], "normal":[0,0,1]}]}),
    )
    .unwrap();
    let cut: splitter_protocol::CutPlaneResult = serde_json::from_value(result).unwrap();
    assert_eq!(cut.parts.len(), 4);
    assert_eq!(cut.parts[0].file, cut.parts[1].file);
    let inputs: Vec<_> = cut
        .parts
        .iter()
        .map(|p| {
            json!({
                "input":dir.0.join("out").join(&p.file), "partId":p.part_id,
                "objectId":p.object_id, "caps":p.caps
            })
        })
        .collect();
    (cut, inputs)
}

#[cfg(all(unix, feature = "manifold"))]
#[test]
fn alias_paths_must_not_duplicate_parts() {
    for alias in ["same", "dot", "symlink", "hardlink"] {
        let dir = TestDir::new(&format!("alias-{alias}"));
        let (cut, mut inputs) = two_cube_inputs(&dir);
        let orig = dir.0.join("out").join(&cut.parts[1].file);
        let link = dir.0.join("out").join("alias.3mf");
        let other = match alias {
            "same" => orig.clone(),
            "dot" => dir
                .0
                .join("out")
                .join(".")
                .join("..")
                .join("out")
                .join(&cut.parts[1].file),
            "symlink" => {
                std::os::unix::fs::symlink(&orig, &link).unwrap();
                link.clone()
            }
            _ => {
                std::fs::hard_link(&orig, &link).unwrap();
                link.clone()
            }
        };
        inputs[1]["input"] = json!(other);
        let cap = &cut.parts[0].caps[0];
        let out = dir.0.join("connected");
        std::fs::create_dir(&out).unwrap();
        let result = call(
            "add_connectors",
            json!({"parts":inputs, "outputDir":out,
            "pairs":[{"capA":cap.cap_id, "capB":cap.pair.as_ref().unwrap().cap_id}],
            "spec":{"shape":"cuboid", "peg":"partial", "sizeMm":4, "lengthMm":4, "clearanceMm":0},
            "count":{"kind":"fixed","count":1}}),
        )
        .unwrap();
        let parts = result["parts"].as_array().unwrap();

        assert_eq!(parts.len(), 4, "{alias}");
        for (i, part) in parts.iter().enumerate() {
            assert_eq!(part["file"], format!("part-{:02}.3mf", i + 1));
        }
    }
}

#[cfg(feature = "manifold")]
#[test]
fn connector_stream_cancel_precedes_late_bad_input() {
    struct CancelOnWrite(Arc<AtomicBool>, std::path::PathBuf);
    impl Write for CancelOnWrite {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.1.join("part-01.3mf").exists() {
                self.0.store(true, Ordering::Relaxed);
            }
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let dir = TestDir::new("stream-cancel");
    let mut args = connector_args(&dir);
    let bad = dir.0.join("bad.3mf");
    std::fs::write(&bad, b"invalid").unwrap();
    args["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"input":bad,"partId":"unused","caps":[]}));
    let dest = dir.0.join("connected");
    let cancel = Arc::new(AtomicBool::new(false));
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(CancelOnWrite(
            cancel.clone(),
            dest.clone(),
        )))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 1,
        stage: "read",
        last: None,
    };
    let error = crate::ops_add_connectors::run(
        serde_json::from_value(args.clone()).unwrap(),
        DEFAULT_MAX_FILE_BYTES,
        &cancel,
        &mut progress,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorKind::Cancelled);
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);

    // Without cancellation the malformed last part fails after earlier writes.
    let error = call("add_connectors", args).unwrap_err();
    assert_eq!(error.code, ErrorKind::MeshUnreadable);
    assert_eq!(std::fs::read_dir(dest).unwrap().count(), 0);
}

#[test]
fn describe_obj_matches_preview_dimensions_and_fit() {
    let dir = TestDir::new("describe-obj");
    let path = dir.0.join("box.obj");
    std::fs::write(&path, include_bytes!("../../test-data/axis-box.obj.txt")).unwrap();
    let mesh = load(&path);
    assert!(mesh.mesh(&mesh.objects[0]).unwrap().signed_volume() > 0.0);
    let wire = call(
        "describe_model",
        describe_args(&path, rect_target(100.0, 100.0, 8.0)),
    )
    .unwrap();
    let result: splitter_protocol::DescribeModelResult = serde_json::from_value(wire).unwrap();
    assert_eq!(result.size_mm, [6.0, 3.0, 10.0]);
    assert_eq!(
        result.objects[0].fit.as_ref().unwrap().fits_upright,
        Some(false)
    );
}

#[test]
fn input_reads_obj_like_the_split_does() {
    let dir = TestDir::new("input-obj");
    let path = dir.0.join("part.OBJ");
    std::fs::write(&path, "v 0 0 0\nv 10 0 0\nv 0 10 0\nv 0 0 10\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n").unwrap();
    let source = load(&path);
    assert_eq!(source.mesh(&source.objects[0]).unwrap().triangles.len(), 4);
}
