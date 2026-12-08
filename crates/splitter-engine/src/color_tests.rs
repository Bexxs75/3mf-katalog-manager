use super::*;
use splitter_3mf::{model::TriColumn, Document};
use splitter_protocol::{AnalyzeColorsResult, ColorSplitResult, SmoothPaintResult};
use std::collections::{BTreeMap, BTreeSet};

fn document(mesh: &splitter_mesh::Mesh, two: bool) -> Document {
    let mut doc = Document::from_meshes(&if two {
        vec![("One", mesh), ("Two", mesh)]
    } else {
        vec![("Painted", mesh)]
    })
    .unwrap();
    let root = doc.root_model_path().to_owned();
    for object in doc.model_mut(&root).unwrap().objects_mut() {
        let codes: Vec<_> = mesh
            .tri_attr
            .iter()
            .map(|&c| {
                splitter_paint::encode_with(
                    &splitter_paint::Node::Leaf(c as u16),
                    splitter_paint::Dialect::BambuStudio,
                )
                .unwrap()
            })
            .collect();
        object
            .mesh_mut()
            .unwrap()
            .tri_columns
            .push(TriColumn::from_values(
                "paint_color",
                codes.iter().map(|s| Some(s.as_str())),
            ));
    }
    doc.package
        .set("Metadata/custom.bin", b"retained project entry".to_vec());
    doc
}
fn invoke(command: &str, args: Value) -> Message {
    let request = Request {
        id: 2,
        cmd: command.into(),
        args,
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&request)),
        Config::default(),
        Some(2),
    );
    messages.last().unwrap().clone()
}
fn value(command: &str, args: Value) -> Value {
    match invoke(command, args) {
        Message::Result { data, .. } => data,
        other => panic!("{other:?}"),
    }
}
fn split_args(dir: &TestDir) -> Value {
    json!({"input":dir.0.join("input.3mf"), "outputDir":dir.0.join("out")})
}
fn cube() -> splitter_mesh::Mesh {
    let mut mesh = project::to_shared(&layered_box(2));
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|t| {
            if mesh.corners(t).iter().map(|p| p[2]).sum::<f64>() / 3.0 < 5.0 {
                1
            } else {
                2
            }
        })
        .collect();
    mesh
}
fn sphere_island() -> splitter_mesh::Mesh {
    let mut mesh = splitter_testkit::models::icosphere(10.0, 3);
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|t| {
            if mesh.corners(t).iter().map(|p| p[2]).sum::<f64>() / 3.0 > 7.0 {
                2
            } else {
                1
            }
        })
        .collect();
    mesh
}
fn fixture(dir: &TestDir, mesh: &splitter_mesh::Mesh, two: bool) -> Vec<u8> {
    let bytes = document(mesh, two).write().unwrap();
    std::fs::write(dir.0.join("input.3mf"), &bytes).unwrap();
    bytes
}
fn partition_case(name: &str, mesh: splitter_mesh::Mesh) {
    let dir = TestDir::new(name);
    let original = fixture(&dir, &mesh, false);
    let analysis: AnalyzeColorsResult = serde_json::from_value(value(
        "analyze_colors",
        json!({"input":dir.0.join("input.3mf")}),
    ))
    .unwrap();
    assert_eq!(analysis.objects.len(), 1);
    assert_eq!(analysis.objects[0].island_count, 2);
    assert!(analysis.objects[0].savings.is_some());
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
    let result: ColorSplitResult =
        serde_json::from_value(value("color_split", split_args(&dir))).unwrap();
    assert_eq!(result.parts.len(), 2);
    let ids: BTreeSet<_> = result.parts.iter().map(|p| &p.part_id).collect();
    assert!(!result.cuts.is_empty());
    for cut in &result.cuts {
        assert!(ids.contains(&cut.part_a));
        assert!(!cut.parts_b.is_empty());
        for id in &cut.parts_b {
            assert!(ids.contains(id));
        }
        for p in result
            .parts
            .iter()
            .filter(|p| p.part_id == cut.part_a || cut.parts_b.contains(&p.part_id))
        {
            assert!(p.cut_ids.contains(&cut.cut_id));
        }
    }
    let mut volume = 0.0;
    let mut colors = BTreeSet::new();
    let mut exterior = BTreeMap::<u32, f64>::new();
    for p in &result.parts {
        assert!(p.watertight && !p.mixed);
        assert!(colors.insert(p.filament));
        *exterior.entry(p.filament).or_default() += p.outer_area_mm2;
        let doc = Document::read(&std::fs::read(dir.0.join("out").join(&p.file)).unwrap()).unwrap();
        assert_eq!(
            doc.package.get("Metadata/custom.bin").unwrap(),
            b"retained project entry"
        );
        let origins = splitter_3mf::origin::origin_parts(&doc).unwrap();
        assert_eq!(origins.len(), 1);
        assert!(origins[0].record.is_some());
        for object in doc.build_objects().unwrap() {
            let m = project::to_shared(&project::painted_mesh(&doc, &object).unwrap());
            let measures = splitter_paintops::measure(&m);
            assert!(measures.watertight);
            assert!(m.tri_attr.iter().all(|&c| c == p.filament));
            volume += measures.signed_volume;
        }
    }
    assert!((volume - mesh.signed_volume()).abs() < mesh.signed_volume().abs() * 1e-9);
    for (color, area) in splitter_paintops::area_by_color(&mesh) {
        assert!((area - exterior[&color]).abs() < area * 1e-9);
    }
    assert_eq!(std::fs::read(dir.0.join("input.3mf")).unwrap(), original);
}
#[test]
fn cube_halves_roundtrip() {
    partition_case("color-cube", cube());
}
#[test]
fn sphere_island_roundtrip() {
    partition_case("color-island", sphere_island());
}
#[test]
fn jagged_partition_roundtrip() {
    partition_case("color-jagged", splitter_testkit::painted::zigzag(3, 8, 1.0));
}

#[test]
fn selections_are_object_scoped_and_keep_the_remainder() {
    for (name, selection) in [
        ("color", json!({"kind":"color","filament":2})),
        (
            "island",
            json!({"kind":"island", "island":{"objectId":1,"islandId":0}}),
        ),
        (
            "list",
            json!({"kind":"islands", "islands":[{"objectId":1,"islandId":0}]}),
        ),
    ] {
        let dir = TestDir::new(&format!("selection-{name}"));
        let mesh = cube();
        fixture(&dir, &mesh, true);
        let mut args = split_args(&dir);
        args["selection"] = selection;
        let r: ColorSplitResult = serde_json::from_value(value("color_split", args)).unwrap();
        assert!(
            (r.parts.iter().map(|p| p.volume_mm3).sum::<f64>() - 2.0 * mesh.signed_volume()).abs()
                < 1e-7
        );
        if name != "color" {
            assert_eq!(r.parts.iter().filter(|p| p.object_id == 2).count(), 1);
        }
    }
}
#[test]
fn invalid_options_and_selection_leave_no_files() {
    let dir = TestDir::new("color-invalid");
    fixture(&dir, &cube(), false);
    for (key, v, expected) in [
        ("method", json!("zigzag"), ErrorKind::Unsupported),
        ("keyDepthMm", json!(0.1), ErrorKind::BadRequest),
        ("keyClearanceMm", json!(-0.1), ErrorKind::BadRequest),
        ("mergeBelowMm2", json!(-1.0), ErrorKind::BadRequest),
        ("inlay_depth_mm", json!(-1.0), ErrorKind::BadRequest),
        (
            "selection",
            json!({"kind":"islands","islands":[]}),
            ErrorKind::BadRequest,
        ),
        (
            "selection",
            json!({"kind":"island","island":{"objectId":1,"islandId":999}}),
            ErrorKind::BadRequest,
        ),
        (
            "selection",
            json!({"kind":"island","island":{"objectId":999,"islandId":0}}),
            ErrorKind::BadRequest,
        ),
        (
            "selection",
            json!({"kind":"color","filament":99}),
            ErrorKind::BadRequest,
        ),
    ] {
        let mut args = split_args(&dir);
        args[key] = v;
        match invoke("color_split", args) {
            Message::Error { error, .. } => assert_eq!(error.code, expected),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
    }
}
#[test]
fn open_mesh_is_analyzed_but_not_exported() {
    let dir = TestDir::new("color-open");
    let mut mesh = cube();
    mesh.triangles.pop();
    mesh.tri_attr.pop();
    fixture(&dir, &mesh, false);
    let r: AnalyzeColorsResult = serde_json::from_value(value(
        "analyze_colors",
        json!({"input":dir.0.join("input.3mf")}),
    ))
    .unwrap();
    assert!(r.objects[0].savings.is_none());
    assert!(matches!(
        invoke("color_split", split_args(&dir)),
        Message::Error { .. }
    ));
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
}
#[test]
fn smoothing_roundtrip_conserves_surface_volume_and_colors() {
    for method in ["laplace", "taubin"] {
        let dir = TestDir::new(&format!("smooth-{method}"));
        let mesh = splitter_testkit::painted::zigzag(3, 8, 1.0);
        let original = fixture(&dir, &mesh, false);
        let before = splitter_paintops::measure(&mesh);
        let r: SmoothPaintResult = serde_json::from_value(value("smooth_paint", json!({"input":dir.0.join("input.3mf"),"output":dir.0.join("smooth.3mf"),"method":method,"strength":1.0,"max_move_mm":2.4}))).unwrap();
        assert!(r.objects[0].boundary_after_mm < r.objects[0].boundary_before_mm);
        let doc = Document::read(&std::fs::read(dir.0.join("smooth.3mf")).unwrap()).unwrap();
        assert_eq!(splitter_3mf::origin::origin_parts(&doc).unwrap().len(), 1);
        let object = &doc.build_objects().unwrap()[0];
        let after = splitter_paintops::measure(&project::to_shared(
            &project::painted_mesh(&doc, object).unwrap(),
        ));
        assert!(after.watertight);
        assert!((after.signed_volume - before.signed_volume).abs() < before.signed_volume * 1e-9);
        assert!((after.total_area - before.total_area).abs() < before.total_area * 1e-9);
        for (c, a) in before.area_by_color {
            assert!((after.area_by_color[&c] - a).abs() < before.total_area * 2e-3);
        }
        assert_eq!(std::fs::read(dir.0.join("input.3mf")).unwrap(), original);
        assert!(matches!(
            invoke(
                "smooth_paint",
                json!({"input":dir.0.join("input.3mf"),"output":dir.0.join("input.3mf")})
            ),
            Message::Error { .. }
        ));
        assert_eq!(std::fs::read(dir.0.join("input.3mf")).unwrap(), original);
    }
}

#[test]
fn cancellation_and_write_conflict_clean_only_owned_files() {
    let dir = TestDir::new("color-cancel");
    fixture(&dir, &cube(), false);
    let shared = Shared::default();
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(shared))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 2,
        stage: "read",
        last: None,
    };
    let cancel = AtomicBool::new(true);
    let args = serde_json::from_value(split_args(&dir)).unwrap();
    assert_eq!(
        crate::ops_colorsplit::split(args, DEFAULT_MAX_FILE_BYTES, &cancel, &mut progress)
            .unwrap_err()
            .code,
        ErrorKind::Cancelled
    );
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
    cancel.store(false, Ordering::Relaxed);
    let owned = dir.0.join("out/part-01.3mf");
    let foreign = dir.0.join("out/part-02.3mf");
    std::fs::write(&foreign, b"foreign").unwrap();
    let mut created = Vec::new();
    crate::ops_colorsplit::write_new(&owned, b"owned", &cancel, &mut created).unwrap();
    let result = crate::ops_colorsplit::write_new(&foreign, b"overwrite", &cancel, &mut created)
        .map(|()| json!({}));
    assert!(crate::ops_colorsplit::cleanup(result, created).is_err());
    assert!(!owned.exists());
    assert_eq!(std::fs::read(&foreign).unwrap(), b"foreign");
}

#[test]
fn smoothing_zero_strength_and_invalid_controls() {
    let dir = TestDir::new("smooth-controls");
    let mesh = cube();
    fixture(&dir, &mesh, false);
    for controls in [
        json!({"strength":-0.1}),
        json!({"strength":1.1}),
        json!({"max_move_mm":0.0}),
        json!({"max_move_mm":-1.0}),
    ] {
        let mut args = json!({"input":dir.0.join("input.3mf"),"output":dir.0.join("smooth.3mf")});
        args.as_object_mut()
            .unwrap()
            .extend(controls.as_object().unwrap().clone());
        match invoke("smooth_paint", args) {
            Message::Error { error, .. } => assert_eq!(error.code, ErrorKind::BadRequest),
            other => panic!("{other:?}"),
        }
        assert!(!dir.0.join("smooth.3mf").exists());
    }
    let r: SmoothPaintResult = serde_json::from_value(value(
        "smooth_paint",
        json!({"input":dir.0.join("input.3mf"),"output":dir.0.join("smooth.3mf"),"strength":0.0}),
    ))
    .unwrap();
    assert_eq!(
        r.objects[0].boundary_before_mm,
        r.objects[0].boundary_after_mm
    );
    assert_eq!(r.objects[0].triangles, mesh.triangles.len());
}

#[cfg(feature = "manifold")]
#[test]
fn manifold_feature_reaches_adapter() {
    let mesh = splitter_testkit::models::cube(10.0);
    let united = splitter_adapters::ManifoldAdapter
        .try_union_all(&[mesh.clone(), mesh])
        .unwrap();
    assert!((united.signed_volume() - 1000.0).abs() < 1e-5);
}

#[test]
fn bambu_parts_preserve_transforms_settings_and_override_filament() {
    let dir = TestDir::new("color-bambu");
    let mut doc = document(&cube(), true);
    let root = doc.root_model_path().to_owned();
    let transforms = ["-1 0 0 0 2 0 0 0 1 30 40 7", "1 0 0 0 1 0 0 0 1 50 0 0"];
    for (item, t) in doc
        .model_mut(&root)
        .unwrap()
        .build_mut()
        .elements_mut()
        .zip(transforms)
    {
        item.set_attr("transform", t);
    }
    let settings = br##"{"filament_colour":["#FF0000","#0000FF"],"layer_height":"0.16"}"##;
    doc.package
        .set("Metadata/project_settings.config", settings.to_vec());
    doc.package.set("Metadata/model_settings.config", br#"<config>
      <object id="1"><metadata key="name" value="One"/><metadata key="extruder" value="1"/><metadata key="wall_loops" value="3"/></object>
      <object id="2"><metadata key="name" value="Two"/><metadata key="extruder" value="1"/><metadata key="wall_loops" value="3"/></object>
      <plate><metadata key="plater_id" value="1"/><model_instance><metadata key="object_id" value="1"/><metadata key="instance_id" value="0"/></model_instance><model_instance><metadata key="object_id" value="2"/><metadata key="instance_id" value="0"/></model_instance></plate>
    </config>"#.to_vec());
    std::fs::write(dir.0.join("input.3mf"), doc.write().unwrap()).unwrap();
    let r: ColorSplitResult =
        serde_json::from_value(value("color_split", split_args(&dir))).unwrap();
    assert_eq!(r.parts.len(), 4);
    assert!((r.parts.iter().map(|p| p.volume_mm3).sum::<f64>() - 3000.0).abs() < 1e-7);
    for p in r.parts {
        let output =
            Document::read(&std::fs::read(dir.0.join("out").join(p.file)).unwrap()).unwrap();
        let objects = output.build_objects().unwrap();
        assert_eq!(objects.len(), 1);
        let object = &objects[0];
        assert_eq!(
            object.transform,
            splitter_3mf::transform::Transform::parse(transforms[p.object_id as usize - 1])
                .unwrap()
        );
        assert_eq!(object.extruder, Some(p.filament));
        assert_eq!(object.plate, Some(1));
        assert_eq!(
            output
                .package
                .get("Metadata/project_settings.config")
                .unwrap(),
            settings
        );
        let cfg = output.model_settings().unwrap().unwrap();
        assert_eq!(cfg.plates[0].instances.len(), 1);
        assert!(cfg
            .object(object.object_id)
            .unwrap()
            .metadata
            .contains(&("wall_loops".into(), "3".into())));
        let volume =
            project::to_shared(&project::painted_mesh(&output, object).unwrap()).signed_volume();
        assert!((volume - p.volume_mm3).abs() < 1e-7);
    }
}

struct CancelAfterOutput {
    cancel: Arc<AtomicBool>,
}
impl Write for CancelAfterOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Ok(Message::Progress { progress, .. }) = serde_json::from_slice(bytes) {
            if progress.stage == "write" && progress.done > 0 {
                self.cancel.store(true, Ordering::Relaxed);
            }
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[test]
fn both_jobs_remove_outputs_when_cancelled_after_writing() {
    for command in ["color_split", "smooth_paint"] {
        let dir = TestDir::new(&format!("cancel-written-{command}"));
        fixture(&dir, &cube(), false);
        let cancel = Arc::new(AtomicBool::new(false));
        let out = Out {
            writer: Arc::new(Mutex::new(Box::new(CancelAfterOutput {
                cancel: cancel.clone(),
            }))),
            broken: Arc::new(AtomicBool::new(false)),
        };
        let mut progress = ProgressSink {
            out: &out,
            id: 2,
            stage: "read",
            last: None,
        };
        let result = if command == "color_split" {
            crate::ops_colorsplit::split(
                serde_json::from_value(split_args(&dir)).unwrap(),
                DEFAULT_MAX_FILE_BYTES,
                &cancel,
                &mut progress,
            )
        } else {
            crate::ops_smooth_paint::smooth(
                serde_json::from_value(
                    json!({"input":dir.0.join("input.3mf"),"output":dir.0.join("out/smooth.3mf")}),
                )
                .unwrap(),
                DEFAULT_MAX_FILE_BYTES,
                &cancel,
                &mut progress,
            )
        };
        assert_eq!(result.unwrap_err().code, ErrorKind::Cancelled);
        assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
    }
}

#[test]
fn already_separate_monochrome_objects_export_without_caps() {
    let dir = TestDir::new("color-separate");
    let mut mesh = cube();
    mesh.tri_attr.fill(1);
    fixture(&dir, &mesh, true);
    let result: ColorSplitResult =
        serde_json::from_value(value("color_split", split_args(&dir))).unwrap();
    assert_eq!(result.parts.len(), 2);
    assert!(result.cuts.is_empty());
    assert!(result.parts.iter().all(|p| p.watertight && !p.mixed));
}

fn moved(mut mesh: splitter_mesh::Mesh, by: [f64; 3]) -> splitter_mesh::Mesh {
    for p in &mut mesh.positions {
        for k in 0..3 {
            p[k] += by[k];
        }
    }
    mesh
}
fn joined(a: &splitter_mesh::Mesh, b: &splitter_mesh::Mesh) -> splitter_mesh::Mesh {
    let mut out = a.clone();
    let base = out.positions.len() as u32;
    out.positions.extend(&b.positions);
    out.triangles
        .extend(b.triangles.iter().map(|t| t.map(|v| v + base)));
    out.tri_attr.extend(&b.tri_attr);
    out
}
fn split_value(dir: &TestDir, extra: Value) -> Result<ColorSplitResult, EngineError> {
    let mut args = split_args(dir);
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    match invoke("color_split", args) {
        Message::Result { data, .. } => Ok(serde_json::from_value(data).unwrap()),
        Message::Error { error, .. } => Err(error),
        other => panic!("{other:?}"),
    }
}
fn total_volume(r: &ColorSplitResult) -> f64 {
    r.parts.iter().map(|p| p.volume_mm3).sum()
}

#[test]
fn layer_play_limits_are_checked_even_without_manifold() {
    let dir = TestDir::new("layer-play-limits");
    for (field, detail) in [
        ("lateralClearanceMm", "invalid_lateral_clearance"),
        ("depthClearanceMm", "invalid_depth_clearance"),
    ] {
        for bad in [-0.01, 1.01] {
            let error = split_value(&dir, json!({"method":"layer",field:bad})).unwrap_err();
            assert_eq!(error.code, ErrorKind::BadRequest);
            assert_eq!(error.detail.as_deref(), Some(detail));
            assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        }
    }
    let caps = value("capabilities", json!({}));
    let commands = caps["commands"].as_array().unwrap();
    assert_eq!(
        commands.iter().any(|c| c == "color_split.layer_clearance"),
        cfg!(feature = "manifold")
    );
}

#[cfg(feature = "manifold")]
#[test]
fn layer_play_handles_more_than_1024_surface_directions() {
    let dir = TestDir::new("layer-play-work-limit");
    let mut mesh = splitter_testkit::models::icosphere(10.0, 4);
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|t| {
            if mesh.corners(t).iter().map(|p| p[2]).sum::<f64>() > 0.0 {
                2
            } else {
                1
            }
        })
        .collect();
    let original = fixture(&dir, &mesh, false);
    // This geometry can exceed GatedInput's 10 s wait; exercise the real operation without
    // manufacturing stdin EOF (which correctly cancels running work).
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(Shared::default()))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 2,
        stage: "read",
        last: None,
    };
    let mut args = split_args(&dir);
    args["method"] = json!("layer");
    args["lateralClearanceMm"] = json!(0.15);
    args["depthClearanceMm"] = json!(0.15);
    let result: ColorSplitResult = serde_json::from_value(
        crate::ops_colorsplit::split(
            serde_json::from_value(args).unwrap(),
            DEFAULT_MAX_FILE_BYTES,
            &AtomicBool::new(false),
            &mut progress,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(result.parts.len() >= 2);
    assert!(result.parts.iter().all(|p| p.watertight));
    assert!(std::fs::read_dir(dir.0.join("out")).unwrap().count() >= 2);
    if result.warnings.iter().any(|w| w == "clearance_skipped") {
        assert!(result
            .warning_details
            .iter()
            .any(|w| w.code == "clearance_skipped" && !w.reason.is_empty()));
    } else {
        assert!(total_volume(&result) < mesh.signed_volume() - 0.1);
    }
    assert_eq!(std::fs::read(dir.0.join("input.3mf")).unwrap(), original);
}

#[cfg(feature = "manifold")]
#[test]
fn layer_play_exports_closed_parts_without_changing_the_input() {
    let dir = TestDir::new("layer-play-export");
    let original = fixture(&dir, &cube(), false);
    let result = split_value(
        &dir,
        json!({"method":"layer", "lateralClearanceMm":0.1, "depthClearanceMm":0.1}),
    )
    .unwrap();
    assert!(result
        .parts
        .iter()
        .all(|p| p.watertight && p.volume_mm3 > 0.0));
    assert!(total_volume(&result) < 1000.0);
    assert!(total_volume(&result) > 800.0);
    assert_eq!(std::fs::read(dir.0.join("input.3mf")).unwrap(), original);
    for file in result
        .parts
        .iter()
        .map(|p| &p.file)
        .collect::<BTreeSet<_>>()
    {
        assert!(!build_objects(&dir.0.join("out").join(file)).is_empty());
    }
}

#[test]
fn shells_touching_along_an_edge_split_by_colour() {
    // Sculpted figures are often closed shells that touch along an edge: four faces there.
    let mesh = joined(&cube(), &moved(cube(), [10.0, 10.0, 0.0]));
    let dir = TestDir::new("color-touching");
    fixture(&dir, &mesh, false);
    let r = split_value(&dir, json!({})).unwrap();
    assert_eq!(r.parts.len(), 4);
    assert!(r.parts.iter().all(|p| p.watertight && !p.mixed));
    assert!((total_volume(&r) - 2000.0).abs() < 1e-6);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn back_to_back_inner_walls_do_not_stop_the_split() {
    // An extra face and its reverse on top of an outer face: an inner wall without volume.
    let mut mesh = cube();
    let t = mesh.triangles[0];
    let c = mesh.tri_attr[0];
    mesh.triangles.extend([t, [t[0], t[2], t[1]]]);
    mesh.tri_attr.extend([c, c]);
    let dir = TestDir::new("color-inner-wall");
    fixture(&dir, &mesh, false);
    let r = split_value(&dir, json!({})).unwrap();
    assert_eq!(r.parts.len(), 2);
    assert!((total_volume(&r) - 1000.0).abs() < 1e-6);
}

#[test]
fn flat_colour_areas_are_left_out_with_a_note() {
    // Top face painted on its own: without inlay its part has no thickness.
    let mut mesh = cube();
    for t in 0..mesh.triangles.len() {
        if mesh.corners(t).iter().all(|p| p[2] > 9.99) {
            mesh.tri_attr[t] = 3;
        }
    }
    let dir = TestDir::new("color-flat");
    fixture(&dir, &mesh, false);
    let r = split_value(&dir, json!({"inlayDepthMm": 0.0})).unwrap();
    assert_eq!(r.parts.len(), 2);
    assert!(
        r.warnings.contains(&"flat_parts_dropped".to_string()),
        "{:?}",
        r.warnings
    );
    assert!((total_volume(&r) - 1000.0).abs() < 1e-6);
    let ids: BTreeSet<_> = r.parts.iter().map(|p| p.part_id.clone()).collect();
    for cut in &r.cuts {
        assert!(ids.contains(&cut.part_a));
        assert!(cut.parts_b.iter().all(|b| ids.contains(b)));
    }
    // With an inlay the area gets material and stays a part.
    let dir = TestDir::new("color-flat-inlay");
    fixture(&dir, &mesh, false);
    let r = split_value(&dir, json!({"inlayDepthMm": 0.8})).unwrap();
    assert_eq!(r.parts.len(), 3);
}

#[test]
fn an_open_painted_mesh_is_named_as_such() {
    let dir = TestDir::new("color-open-named");
    let mut mesh = cube();
    mesh.triangles.pop();
    mesh.tri_attr.pop();
    fixture(&dir, &mesh, false);
    let error = split_value(&dir, json!({})).unwrap_err();
    assert_eq!(error.code, ErrorKind::GeometryFailed);
    assert_eq!(error.detail.as_deref(), Some("color_mesh_open"));
}

#[test]
fn filament_colours_and_names_come_from_the_project() {
    let dir = TestDir::new("color-looks");
    let mut doc = document(&cube(), false);
    doc.package.set(
        splitter_3mf::bambu::PROJECT_SETTINGS,
        br##"{"filament_colour":["#FF0000","#00ff00"],"filament_type":["PLA","PETG"],
        "filament_settings_id":["Bambu PLA Basic @BBL X1C",""]}"##
            .to_vec(),
    );
    std::fs::write(dir.0.join("input.3mf"), doc.write().unwrap()).unwrap();
    let a: AnalyzeColorsResult = serde_json::from_value(value(
        "analyze_colors",
        json!({"input":dir.0.join("input.3mf")}),
    ))
    .unwrap();
    let looks: Vec<_> = a.objects[0]
        .filaments
        .iter()
        .map(|f| (f.filament, f.color.clone(), f.name.clone()))
        .collect();
    assert_eq!(
        looks,
        vec![
            (1, Some("#FF0000".into()), Some("Bambu PLA Basic".into())),
            (2, Some("#00ff00".into()), Some("PETG".into())),
        ]
    );
    let r = split_value(&dir, json!({})).unwrap();
    for p in &r.parts {
        let expected = if p.filament == 1 {
            "#FF0000"
        } else {
            "#00ff00"
        };
        assert_eq!(p.color.as_deref(), Some(expected));
    }
}

#[test]
fn interlocking_parts_get_a_key_and_a_socket() {
    let dir = TestDir::new("color-keys");
    fixture(&dir, &cube(), false);
    let tight = split_value(
        &dir,
        json!({"method":"interlock","keyDepthMm":2.0,"keyClearanceMm":0.0}),
    )
    .unwrap();
    assert_eq!(tight.parts.len(), 2);
    assert!(
        tight.cuts.iter().any(|c| c.kind == "interlock"),
        "{:?}",
        tight.cuts
    );
    assert!(tight.parts.iter().all(|p| p.watertight));
    assert!((total_volume(&tight) - 1000.0).abs() < 1e-6);
    // A key smaller than its socket: the gap is the only volume that goes missing.
    let dir = TestDir::new("color-keys-play");
    fixture(&dir, &cube(), false);
    let loose = split_value(&dir, json!({"method":"interlock","keyClearanceMm":0.2})).unwrap();
    let gap = 1000.0 - total_volume(&loose);
    assert!(gap > 0.1 && gap < 20.0, "{gap}");
    assert!(loose.parts.iter().all(|p| p.watertight));
}

#[test]
fn small_islands_take_their_neighbours_colour_when_asked() {
    let mut mesh = cube();
    // One side triangle (25 mm²) of the lower half gets a third colour.
    let t = (0..mesh.triangles.len())
        .find(|&t| mesh.tri_attr[t] == 1 && mesh.corners(t).iter().all(|p| p[0] == 0.0))
        .unwrap();
    mesh.tri_attr[t] = 3;
    let dir = TestDir::new("color-crumbs");
    fixture(&dir, &mesh, false);
    let count = |merge: f64| -> usize {
        let a: AnalyzeColorsResult = serde_json::from_value(value(
            "analyze_colors",
            json!({"input":dir.0.join("input.3mf"), "mergeBelowMm2": merge}),
        ))
        .unwrap();
        a.objects[0].island_count
    };
    assert_eq!(count(0.0), 3);
    assert_eq!(count(30.0), 2);
    let r = split_value(&dir, json!({"mergeBelowMm2": 30.0})).unwrap();
    assert_eq!(r.parts.len(), 2);
    assert!(r.parts.iter().all(|p| p.filament != 3));
}

#[test]
fn flat_cut_faces_are_offered_for_connectors() {
    let dir = TestDir::new("color-caps");
    fixture(&dir, &cube(), false);
    let r = split_value(&dir, json!({})).unwrap();
    let (a, b) = (&r.parts[0], &r.parts[1]);
    assert_eq!((a.caps.len(), b.caps.len()), (1, 1));
    let (ca, cb) = (&a.caps[0], &b.caps[0]);
    assert!((ca.area_mm2 - 100.0).abs() < 1e-6 && (cb.area_mm2 - 100.0).abs() < 1e-6);
    assert_eq!(ca.plane, cb.plane);
    assert!((ca.normal[2] + cb.normal[2]).abs() < 1e-9 && ca.normal[2].abs() > 0.999);
    assert!((ca.centroid[2] - 5.0).abs() < 1e-9);
    assert_eq!(ca.pair.as_ref().unwrap().cap_id, cb.cap_id);
    assert_eq!(cb.pair.as_ref().unwrap().part_id, a.part_id);
    // The connector planner finds both faces again in the part files.
    let parts: Vec<_> = [a, b]
        .iter()
        .map(|p| json!({"input": dir.0.join("out").join(&p.file), "partId": p.part_id, "caps": p.caps}))
        .collect();
    let plan = value(
        "plan_connectors",
        json!({"parts": parts, "pairs": [{"capA": ca.cap_id, "capB": cb.cap_id}],
            "spec": {"shape": "cylinder", "peg": "partial", "sizeMm": 3, "lengthMm": 2, "clearanceMm": 0.2},
            "count": {"kind": "fixed", "count": 1}, "minWallMm": 1.0, "minSpacingMm": 2.0}),
    );
    assert_eq!(plan["pairs"].as_array().unwrap().len(), 1, "{plan}");
    // Keyed faces are not flat: no connectors are offered there.
    let dir = TestDir::new("color-caps-keys");
    fixture(&dir, &cube(), false);
    let r = split_value(&dir, json!({"method":"interlock"})).unwrap();
    assert!(r.parts.iter().all(|p| p.caps.is_empty()));
}

#[cfg(feature = "manifold")]
fn build_objects(path: &std::path::Path) -> Vec<splitter_3mf::document::BuildObject> {
    let doc = Document::read_from(std::fs::File::open(path).unwrap(), &Default::default()).unwrap();
    doc.build_objects().unwrap()
}

#[cfg(feature = "manifold")]
#[test]
fn colour_layers_give_one_printable_file_per_colour() {
    // Two cubes, each with its upper half painted: the colour is a 1.2 mm shell, not a sheet.
    let dir = TestDir::new("color-layer");
    fixture(&dir, &cube(), true);
    let r = split_value(&dir, json!({"method":"layer"})).unwrap();
    assert_eq!(r.parts.len(), 4, "{r:?}");
    let files: BTreeSet<_> = r.parts.iter().map(|p| p.file.clone()).collect();
    assert_eq!(
        files.into_iter().collect::<Vec<_>>(),
        ["part-01.3mf", "part-02.3mf"]
    );
    for p in &r.parts {
        let base = p.filament == 1;
        assert_eq!(p.file, if base { "part-01.3mf" } else { "part-02.3mf" });
        assert_eq!(p.role.as_deref(), Some(if base { "base" } else { "color" }));
        assert!(p.watertight && p.solids == Some(1));
        // A shell of 1.2 mm under 300 mm² of paint: about a third of the cube, not a sheet.
        if base {
            assert!((600.0..760.0).contains(&p.volume_mm3), "{p:?}");
        } else {
            assert!((240.0..400.0).contains(&p.volume_mm3), "{p:?}");
            assert!((p.min_thickness_mm.unwrap() - 1.2).abs() < 0.05, "{p:?}");
            assert_eq!(p.color.as_deref(), None);
        }
    }
    assert!((total_volume(&r) - 2000.0).abs() < 1e-3);
    // No connection was requested, so the colour parts are loose: the glue hint is expected.
    assert_eq!(r.warnings, vec!["glue_recommended".to_string()]);
    // Both colour shells are in one file, each an object of its own, lying on the bed.
    let out = dir.0.join("out");
    let colour = build_objects(&out.join("part-02.3mf"));
    assert_eq!(colour.len(), 2);
    // On the bed: the lowest point of each shell is at Z = 0.
    for object in &colour {
        let doc = Document::read(&std::fs::read(out.join("part-02.3mf")).unwrap()).unwrap();
        let mesh = project::painted_mesh(&doc, object).unwrap();
        let low = mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f64::INFINITY, f64::min);
        assert!(low.abs() < 1e-6, "{low}");
    }
    assert_eq!(build_objects(&out.join("part-01.3mf")).len(), 2);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
}

/// A gable roof on its own: 40 mm wide, 20 mm high, 30 mm long, both sides at 45°. The roof
/// sides (triangles 4-5 left, 6-7 right) carry colour 2 where `painted` says so.
#[cfg(feature = "manifold")]
fn gable(painted: &[usize]) -> splitter_mesh::Mesh {
    let positions = vec![
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0],
        [20.0, 0.0, 20.0],
        [0.0, 30.0, 0.0],
        [40.0, 30.0, 0.0],
        [20.0, 30.0, 20.0],
    ];
    let triangles = vec![
        [0, 1, 2],
        [3, 5, 4],
        [0, 3, 4],
        [0, 4, 1],
        [0, 2, 5],
        [0, 5, 3],
        [1, 4, 5],
        [1, 5, 2],
    ];
    let tri_attr = (0..triangles.len())
        .map(|t| if painted.contains(&t) { 2 } else { 1 })
        .collect();
    splitter_mesh::Mesh {
        positions,
        triangles,
        tri_attr,
    }
}

/// Height and the area resting on Z = 0 of every object of a written part file, and whether
/// any of them still carries colour paint.
#[cfg(feature = "manifold")]
fn lying(path: &std::path::Path) -> (Vec<(f64, f64)>, bool) {
    let doc = Document::read(&std::fs::read(path).unwrap()).unwrap();
    let mut painted = false;
    let rests = build_objects(path)
        .iter()
        .map(|object| {
            let resolved = doc
                .resolve_object_in(&object.model_path, object.object_id)
                .unwrap();
            painted |= resolved
                .columns
                .iter()
                .any(|c| c.name == "paint_color" && c.count() > 0);
            let mesh = project::painted_mesh(&doc, object).unwrap();
            let z = |i: u32| mesh.positions[i as usize][2];
            let (lo, hi) = mesh
                .positions
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                    (a.min(p[2]), b.max(p[2]))
                });
            let resting: f64 = mesh
                .triangles
                .iter()
                .filter(|t| t.iter().all(|&i| (z(i) - lo).abs() < 1e-6))
                .map(|t| {
                    let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                    let (u, v) = (
                        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
                    );
                    let n = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
                })
                .sum();
            assert!(lo.abs() < 1e-6, "{lo}");
            (hi - lo, resting)
        })
        .collect();
    (rests, painted)
}

#[cfg(feature = "manifold")]
#[test]
fn loose_colour_solids_lie_flat_and_stay_whole() {
    // One painted roof side: a plate at 45°. It goes flat onto its broad side.
    let dir = TestDir::new("color-layer-flat-one");
    fixture(&dir, &gable(&[4, 5]), false);
    let r = split_value(&dir, json!({"method":"layer"})).unwrap();
    let colour = r.parts.iter().find(|p| p.filament == 2).unwrap();
    assert_eq!(colour.solids, Some(1), "{r:?}");
    assert!((total_volume(&r) - 12_000.0).abs() < 1.0, "{r:?}");
    let (rests, painted) = lying(&dir.0.join("out").join(&colour.file));
    assert_eq!(rests.len(), 1);
    let (height, resting) = rests[0];
    assert!(height < 1.5, "plate still stands: {height} mm high");
    assert!(resting > 700.0, "{resting} mm² on the bed");
    assert!(!painted, "a colour file prints in its one filament");
    // The house stays as it was modelled: on its floor.
    let base = r.parts.iter().find(|p| p.filament == 1).unwrap();
    let (rests, painted) = lying(&dir.0.join("out").join(&base.file));
    assert!(rests[0].0 > 19.0 && rests[0].1 > 1_000.0, "{rests:?}");
    assert!(!painted);

    // Both sides painted: the roof is one solid joined at the ridge. It is not torn apart and
    // lies on one of its sides instead of standing on the two narrow eaves.
    let dir = TestDir::new("color-layer-flat-both");
    fixture(&dir, &gable(&[4, 5, 6, 7]), false);
    let r = split_value(&dir, json!({"method":"layer"})).unwrap();
    let colour = r.parts.iter().find(|p| p.filament == 2).unwrap();
    assert_eq!(colour.solids, Some(1), "{r:?}");
    let (rests, _) = lying(&dir.0.join("out").join(&colour.file));
    assert_eq!(rests.len(), 1);
    assert!(rests[0].1 > 700.0, "{rests:?}");
}

/// Every build item of a written file: (plate it is on, world box in X/Y), plus the plate grid.
#[cfg(feature = "manifold")]
fn on_plates(path: &std::path::Path) -> (splitter_3mf::bambu::PlateGrid, Vec<(u32, [f64; 4])>) {
    let doc = Document::read(&std::fs::read(path).unwrap()).unwrap();
    let grid = doc.plate_grid().unwrap();
    let items = doc
        .build_objects()
        .unwrap()
        .iter()
        .map(|b| {
            let mesh = doc.resolve_object(b.object_id).unwrap().mesh;
            let mut r = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &mesh.positions {
                let q = b.transform.apply(*p);
                r = [
                    r[0].min(q[0]),
                    r[1].min(q[1]),
                    r[2].max(q[0]),
                    r[3].max(q[1]),
                ];
            }
            (b.plate.unwrap(), r)
        })
        .collect();
    assert!(splitter_3mf::verify::plate_position_mismatches(&doc).is_empty());
    (grid, items)
}

#[cfg(feature = "manifold")]
#[test]
fn colour_layers_stay_on_the_plates_of_the_printer() {
    check_colour_layer_plates(false);
}

#[cfg(feature = "manifold")]
#[test]
fn colour_layers_with_supports_keep_ten_mm_on_the_plates() {
    check_colour_layer_plates(true);
}

#[cfg(feature = "manifold")]
fn check_colour_layer_plates(supports: bool) {
    // A Bambu project with a 100 × 100 mm bed and two plates: the house stands on plate 2, near
    // its right edge (plate 2 spans X 120..220). Its roof, laid flat, would land in the house.
    let dir = TestDir::new(if supports {
        "color-layer-supports"
    } else {
        "color-layer-plates"
    });
    let mut doc = document(&gable(&[4, 5, 6, 7]), false);
    let id = doc.build_objects().unwrap()[0].object_id;
    project::set_transforms(
        &mut doc,
        &BTreeMap::from([(
            id,
            splitter_3mf::Transform::IDENTITY.translated([175.0, 10.0, 0.0]),
        )]),
    )
    .unwrap();
    doc.package.set(
        splitter_3mf::bambu::PROJECT_SETTINGS,
        serde_json::to_vec(&json!({
            "printable_area": ["0x0", "100x0", "100x100", "0x100"],
            "filament_colour": ["#FFFFFF", "#C0392B"],
            "raft_first_layer_expansion": "-1",
            "enable_support": if supports { "1" } else { "0" }
        }))
        .unwrap(),
    );
    doc.package.set(
        splitter_3mf::bambu::MODEL_SETTINGS,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<config>
 <object id="{id}"><metadata key="name" value="Haus"/><metadata key="extruder" value="1"/></object>
 <plate><metadata key="plater_id" value="1"/><metadata key="plater_name" value="leer"/></plate>
 <plate><metadata key="plater_id" value="2"/><metadata key="plater_name" value="Haus"/>
  <model_instance><metadata key="object_id" value="{id}"/><metadata key="instance_id" value="0"/><metadata key="identify_id" value="7"/></model_instance>
 </plate>
</config>"#
        )
        .into_bytes(),
    );
    std::fs::write(dir.0.join("input.3mf"), doc.write().unwrap()).unwrap();
    let r = split_value(&dir, json!({"method":"layer"})).unwrap();
    assert!(
        !r.warnings.contains(&"part_larger_than_bed".to_owned()),
        "{r:?}"
    );
    for file in ["part-01.3mf", "part-02.3mf"] {
        let path = dir.0.join("out").join(file);
        let (grid, items) = on_plates(&path);
        // The empty plate 1 of the source is gone: the parts start on plate 1, which keeps the
        // name of the plate they came from.
        assert_eq!(grid.plate_count, 1, "{file}");
        let doc = Document::read(&std::fs::read(&path).unwrap()).unwrap();
        let settings = doc.model_settings().unwrap().unwrap();
        assert_eq!(settings.plates.len(), 1);
        assert_eq!(settings.plates[0].name, "Haus");
        for (k, (plate, b)) in items.iter().enumerate() {
            assert_eq!(*plate, 1);
            let o = grid.origin(*plate);
            assert!(
                b[0] >= o[0] - 1e-6 && b[2] <= o[0] + 100.0 + 1e-6,
                "{file} {k} {b:?}"
            );
            assert!(
                b[1] >= o[1] - 1e-6 && b[3] <= o[1] + 100.0 + 1e-6,
                "{file} {k} {b:?}"
            );
        }
        for a in 0..items.len() {
            for c in a + 1..items.len() {
                let (x, y) = (items[a].1, items[c].1);
                let gap = if supports { 10.0 } else { 5.0 } - 1e-6;
                assert!(
                    x[2] + gap <= y[0]
                        || y[2] + gap <= x[0]
                        || x[3] + gap <= y[1]
                        || y[3] + gap <= x[1],
                    "{file}: {a} and {c} are closer than {gap} mm"
                );
            }
        }
        // Project settings go through as they are (Bambu Studio writes -1 = automatic here).
        let settings = doc
            .package
            .get(splitter_3mf::bambu::PROJECT_SETTINGS)
            .unwrap();
        assert!(String::from_utf8_lossy(settings).contains(r#""raft_first_layer_expansion":"-1""#));
    }
}

#[cfg(feature = "manifold")]
#[test]
fn colour_layers_by_island_and_their_limits() {
    let dir = TestDir::new("color-layer-island");
    // Two cubes side by side in one object: two colour solids.
    let mesh = joined(&cube(), &moved(cube(), [30.0, 0.0, 0.0]));
    fixture(&dir, &mesh, false);
    let r = split_value(
        &dir,
        json!({"method":"layer","grouping":"island","layerDepthMm":2.0}),
    )
    .unwrap();
    let colour: Vec<_> = r.parts.iter().filter(|p| p.filament == 2).collect();
    assert_eq!(colour.len(), 2);
    assert_ne!(colour[0].file, colour[1].file);
    assert!(colour.iter().all(|p| p.solids == Some(1) && p.watertight));
    assert!((total_volume(&r) - 2000.0).abs() < 1e-3);
    std::fs::remove_dir_all(dir.0.join("out")).unwrap();
    std::fs::create_dir(dir.0.join("out")).unwrap();
    // One file per colour: the two shells would lie apart anyway, nothing is moved.
    let r = split_value(&dir, json!({"method":"layer","layerDepthMm":2.0})).unwrap();
    assert_eq!(r.parts.iter().filter(|p| p.filament == 2).count(), 1);
    assert_eq!(
        r.parts.iter().find(|p| p.filament == 2).unwrap().solids,
        Some(2)
    );
    assert_eq!(build_objects(&dir.0.join("out/part-02.3mf")).len(), 2);
    for (extra, detail) in [
        (
            json!({"method":"layer","layerDepthMm":0.0}),
            "invalid_layer_depth",
        ),
        (
            json!({"method":"layer","minWallMm":-1.0}),
            "invalid_min_wall",
        ),
        (json!({"method":"layer","grouping":"x"}), "invalid_grouping"),
        (
            json!({"method":"layer","selection":{"kind":"color","filament":7}}),
            "unknown_color",
        ),
    ] {
        std::fs::remove_dir_all(dir.0.join("out")).unwrap();
        std::fs::create_dir(dir.0.join("out")).unwrap();
        let error = split_value(&dir, extra).unwrap_err();
        assert_eq!(error.detail.as_deref(), Some(detail));
        assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
    }
}

#[cfg(feature = "manifold")]
#[test]
fn colour_areas_too_small_for_a_part_are_named() {
    let dir = TestDir::new("color-layer-small");
    fixture(&dir, &cube(), false);
    // 281 mm³ of colour, but nothing below 400 mm³ may be a part.
    let error = split_value(&dir, json!({"method":"layer","minPartVolumeMm3":400.0})).unwrap_err();
    assert_eq!(error.detail.as_deref(), Some("color_layers_too_small"));
}

#[cfg(not(feature = "manifold"))]
#[test]
fn colour_layers_need_the_boolean_kernel() {
    let dir = TestDir::new("color-layer-none");
    fixture(&dir, &cube(), false);
    let error = split_value(&dir, json!({"method":"layer"})).unwrap_err();
    assert_eq!(error.detail.as_deref(), Some("manifold_unavailable"));
}

#[test]
fn layer_peg_limits_are_rejected_before_io_and_capability_matches_kernel() {
    let dir = TestDir::new("layer-peg-limits");
    for (field, lo, hi, detail) in [
        ("pegDiameterMm", 0.5, 20.0, "invalid_peg_diameter"),
        ("pegLengthMm", 0.2, 20.0, "invalid_peg_length"),
        ("pegClearanceMm", 0.0, 1.0, "invalid_peg_clearance"),
        ("pegSpacingMm", 1.0, 100.0, "invalid_peg_spacing"),
    ] {
        for bad in [lo - 0.01, hi + 0.01] {
            let error = split_value(&dir, json!({"method":"layer",field:bad})).unwrap_err();
            assert_eq!(error.code, ErrorKind::BadRequest);
            assert_eq!(error.detail.as_deref(), Some(detail));
            assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        }
    }
    let caps = value("capabilities", json!({}));
    assert_eq!(
        caps["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "color_split.layer_pegs"),
        cfg!(feature = "manifold")
    );
}

#[test]
fn layer_rebate_limits_and_capability_are_checked_before_io() {
    let dir = TestDir::new("layer-rebate-limits");
    for (field, lo, hi, detail) in [
        ("lipMm", 0.1, 10.0, "invalid_lip"),
        ("rebateWidthMm", 0.1, 20.0, "invalid_rebate_width"),
        ("rebateClearanceMm", 0.1, 1.0, "invalid_rebate_clearance"),
    ] {
        for bad in [lo - 0.01, hi + 0.01] {
            let error = split_value(
                &dir,
                json!({"method":"layer", "connection":"auto", field:bad}),
            )
            .unwrap_err();
            assert_eq!(error.code, ErrorKind::BadRequest);
            assert_eq!(error.detail.as_deref(), Some(detail));
            assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        }
    }
    let caps = value("capabilities", json!({}));
    assert_eq!(
        caps["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "color_split.layer_rebate"),
        cfg!(feature = "manifold")
    );
}

#[cfg(feature = "manifold")]
#[test]
fn disabled_pegs_preserve_normalized_response_and_every_3mf_entry() {
    let mut previous = None;
    for explicit in [false, true] {
        let dir = TestDir::new("layer-pegs-disabled");
        fixture(&dir, &cube(), false);
        let mut args =
            json!({"method":"layer", "lateralClearanceMm":0.15, "depthClearanceMm":0.15});
        if explicit {
            args["pegs"] = json!(false);
            args["pegDiameterMm"] = json!(8.0);
        }
        let result = split_value(&dir, args).unwrap();
        assert_eq!(result.pegs_placed, None);
        let wire = serde_json::to_string(&result)
            .unwrap()
            .replace(&result.run_id, "RUN");
        let mut files = BTreeMap::new();
        for file in result
            .parts
            .iter()
            .map(|p| &p.file)
            .collect::<BTreeSet<_>>()
        {
            let bytes = std::fs::read(dir.0.join("out").join(file)).unwrap();
            let package =
                splitter_3mf::package::Package::read(&bytes, &Default::default()).unwrap();
            let entries: BTreeMap<_, _> = package
                .entries
                .into_iter()
                .map(|e| {
                    let data = match String::from_utf8(e.data) {
                        Ok(text) => text.replace(&result.run_id, "RUN").into_bytes(),
                        Err(binary) => binary.into_bytes(),
                    };
                    (e.name, data)
                })
                .collect();
            files.insert(file.clone(), entries);
        }
        let normalized = (wire, files);
        if let Some(before) = previous {
            assert_eq!(before, normalized);
        }
        previous = Some(normalized);
    }
}

#[cfg(feature = "manifold")]
#[test]
fn glue_hint_appears_only_for_islands_without_connection() {
    let dir = TestDir::new("layer-glue-hint");
    let mut mesh = cube();
    for p in &mut mesh.positions {
        p[0] *= 4.0;
        p[1] *= 4.0;
    }
    for t in 0..mesh.triangles.len() {
        mesh.tri_attr[t] = if mesh.corners(t).iter().all(|p| (p[2] - 10.0).abs() < 1e-6) {
            2
        } else {
            1
        };
    }
    fixture(&dir, &mesh, false);
    let none = split_value(&dir, json!({"method":"layer", "connection":"none"})).unwrap();
    assert!(none.warnings.iter().any(|w| w == "glue_recommended"));
    let dir = TestDir::new("layer-glue-hint-pegs");
    fixture(&dir, &mesh, false);
    let pegs = split_value(
        &dir,
        json!({"method":"layer", "pegs":true, "lateralClearanceMm":0.15,
        "depthClearanceMm":0.15, "pegClearanceMm":0.0}),
    )
    .unwrap();
    assert_eq!(pegs.pegs_islands_without, Some(0));
    assert!(!pegs.warnings.iter().any(|w| w == "glue_recommended"));
}

#[cfg(feature = "manifold")]
#[test]
fn glue_hint_in_auto_follows_the_per_island_result() {
    // R2: with a per-island result the hint depends on islands of kind "none", not on the
    // peg counter alone.
    let painted = |scale_z: f64| {
        let mut mesh = cube();
        for p in &mut mesh.positions {
            p[0] *= 4.0;
            p[1] *= 4.0;
            p[2] *= scale_z;
        }
        let top = 10.0 * scale_z;
        for t in 0..mesh.triangles.len() {
            mesh.tri_attr[t] = if mesh.corners(t).iter().all(|p| (p[2] - top).abs() < 1e-6) {
                2
            } else {
                1
            };
        }
        mesh
    };
    let dir = TestDir::new("layer-glue-auto-thick");
    fixture(&dir, &painted(1.0), false);
    let thick = split_value(
        &dir,
        json!({"method":"layer", "connection":"auto", "lateralClearanceMm":0.15,
        "depthClearanceMm":0.15, "pegClearanceMm":0.0}),
    )
    .unwrap();
    assert!(thick.connection_by_island.iter().all(|c| c.kind != "none"));
    assert!(!thick.warnings.iter().any(|w| w == "glue_recommended"));
    // A thin separate roof over a 1.7 mm wall cannot take pegs, but auto connects it with
    // ribs or a rebate: no island is loose, so no hint, although the peg counter is above zero.
    let slab = |z0: f64, painted_top: bool| {
        let mut mesh = cube();
        for p in &mut mesh.positions {
            p[0] *= 2.0;
            p[1] *= 2.0;
            p[2] = p[2] * 0.17 + z0;
        }
        let top = 1.7 + z0;
        for t in 0..mesh.triangles.len() {
            mesh.tri_attr[t] =
                if painted_top && mesh.corners(t).iter().all(|p| (p[2] - top).abs() < 1e-6) {
                    2
                } else {
                    1
                };
        }
        mesh
    };
    let mut mesh = slab(10.0, true);
    mesh.append(&slab(0.0, false));
    let dir = TestDir::new("layer-glue-auto-ribs");
    fixture(&dir, &mesh, false);
    let thin = split_value(
        &dir,
        json!({"method":"layer", "connection":"auto", "lateralClearanceMm":0.15,
        "depthClearanceMm":0.15, "pegClearanceMm":0.0, "minVolumeMm3":0.0}),
    )
    .unwrap();
    assert!(
        thin.connection_by_island.iter().any(|c| c.kind == "rib" || c.kind == "rebate"),
        "{:?}",
        thin.connection_by_island
    );
    assert!(thin.connection_by_island.iter().all(|c| c.kind != "none"));
    assert!(!thin.warnings.iter().any(|w| w == "glue_recommended"));
}

#[cfg(feature = "manifold")]
#[test]
fn layer_pegs_export_watertight_parts_and_counts() {
    let dir = TestDir::new("layer-pegs-export");
    let mut mesh = cube();
    for p in &mut mesh.positions {
        p[0] *= 4.0;
        p[1] *= 4.0;
    }
    for t in 0..mesh.triangles.len() {
        mesh.tri_attr[t] = if mesh.corners(t).iter().all(|p| (p[2] - 10.0).abs() < 1e-6) {
            2
        } else {
            1
        };
    }
    let original = fixture(&dir, &mesh, false);
    let result = split_value(
        &dir,
        json!({"method":"layer", "pegs":true,
        "lateralClearanceMm":0.15, "depthClearanceMm":0.15, "pegClearanceMm":0.0}),
    )
    .unwrap();
    assert_eq!(result.pegs_placed, Some(9));
    assert_eq!(result.pegs_islands_without, Some(0));
    assert!(!result.warnings.iter().any(|w| w == "pegs_skipped"));
    assert!(result
        .parts
        .iter()
        .all(|p| p.watertight && p.solids == Some(1)));
    assert_eq!(std::fs::read(dir.0.join("input.3mf")).unwrap(), original);
    for file in result
        .parts
        .iter()
        .map(|p| &p.file)
        .collect::<BTreeSet<_>>()
    {
        assert!(!build_objects(&dir.0.join("out").join(file)).is_empty());
    }
}

#[test]
fn ribs_limits_and_capability_are_checked_before_io() {
    let dir = TestDir::new("ribs-limits");
    for (field, bad, detail) in [
        ("ribCount", 65.0, "invalid_rib_count"),
        ("ribSpacingMm", 0.0, "invalid_rib_spacing_mm"),
        ("ribWidthMm", 0.0, "invalid_rib_width_mm"),
        ("ribThicknessMm", 0.0, "invalid_rib_thickness_mm"),
        ("ribReachMm", 51.0, "invalid_rib_reach_mm"),
        ("ribClearanceMm", -0.01, "invalid_rib_clearance_mm"),
    ] {
        let mut args = json!({"method":"layer","connection":"ribs",field:bad});
        if field == "ribCount" {
            args[field] = json!(65);
        }
        let error = split_value(&dir, args).unwrap_err();
        assert_eq!(error.code, ErrorKind::BadRequest);
        assert_eq!(error.detail.as_deref(), Some(detail));
    }
    let caps = value("capabilities", json!({}));
    assert_eq!(
        caps["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "color_split.layer_ribs"),
        cfg!(feature = "manifold")
    );
}

/// Appends the faces of the box `lo..hi` (grid cells of `step` mm, so neighbouring boxes meet
/// on identical vertices) to `mesh`. `skip` leaves faces out as `(axis, upper side)`. Every face
/// is cut along the same diagonal of its grid, so two opposite faces get different diagonals.
fn push_box(
    mesh: &mut splitter_mesh::Mesh,
    (lo, hi): ([f64; 3], [f64; 3]),
    colour: u32,
    skip: &[(usize, bool)],
) {
    let step = 5.0;
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let cells = |a: usize| ((hi[a] - lo[a]) / step).round() as usize;
        for side in [false, true] {
            if skip.contains(&(axis, side)) {
                continue;
            }
            let point = |i: usize, j: usize| {
                let mut p = [0.0; 3];
                p[axis] = if side { hi[axis] } else { lo[axis] };
                p[u] = lo[u] + (hi[u] - lo[u]) * i as f64 / cells(u) as f64;
                p[v] = lo[v] + (hi[v] - lo[v]) * j as f64 / cells(v) as f64;
                p
            };
            for i in 0..cells(u) {
                for j in 0..cells(v) {
                    let mut q = [
                        point(i, j),
                        point(i + 1, j),
                        point(i + 1, j + 1),
                        point(i, j + 1),
                    ];
                    if !side {
                        q.reverse();
                    }
                    let base = mesh.positions.len() as u32;
                    mesh.positions.extend(q);
                    for t in [[0, 1, 2], [0, 2, 3]] {
                        mesh.triangles.push(t.map(|k| base + k));
                        mesh.tri_attr.push(colour);
                    }
                }
            }
        }
    }
}

/// A U-shaped solid whose two arms touch along a zero-width slit: the arm walls lie on top of
/// each other on shared grid vertices and are triangulated along different diagonals, so they
/// do not cancel and every grid edge inside the wall has four faces. The whole is closed and
/// consistently oriented. The left half is colour 1, the right half colour 2.
fn slit_u(right_first: bool) -> splitter_mesh::Mesh {
    let mut mesh = splitter_mesh::Mesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        tri_attr: Vec::new(),
    };
    let left = |mesh: &mut splitter_mesh::Mesh| {
        // Foot (fused with its arm and with the right foot) and arm.
        push_box(
            mesh,
            ([0., 0., 0.], [10., 10., 10.]),
            1,
            &[(1, true), (0, true)],
        );
        push_box(mesh, ([0., 10., 0.], [10., 30., 10.]), 1, &[(1, false)]);
    };
    let right = |mesh: &mut splitter_mesh::Mesh| {
        push_box(
            mesh,
            ([10., 0., 0.], [20., 10., 10.]),
            2,
            &[(1, true), (0, false)],
        );
        push_box(mesh, ([10., 10., 0.], [20., 30., 10.]), 2, &[(1, false)]);
    };
    if right_first {
        right(&mut mesh);
        left(&mut mesh);
    } else {
        left(&mut mesh);
        right(&mut mesh);
    }
    splitter_mesh::weld_vertices(&mesh, 0.0)
}

/// Turns the mesh about two axes, which puts rounding noise on faces that lie on top of each other.
fn turned(mut mesh: splitter_mesh::Mesh, a: f64, b: f64) -> splitter_mesh::Mesh {
    for p in &mut mesh.positions {
        let (x, y) = (
            p[0] * a.cos() - p[1] * a.sin(),
            p[0] * a.sin() + p[1] * a.cos(),
        );
        let (y, z) = (y * b.cos() - p[2] * b.sin(), y * b.sin() + p[2] * b.cos());
        *p = [x, y, z];
    }
    mesh
}

/// Number of edges with more than two faces left after the shells were separated.
fn four_face_edges(mut mesh: splitter_mesh::Mesh) -> usize {
    splitter_repair::separate_shells(&mut mesh);
    splitter_mesh::Topology::build(&mesh)
        .non_manifold_edges()
        .len()
}

#[test]
fn arms_touching_along_a_wall_split_by_colour() {
    // Two arms of one solid lie on top of each other. Which of the four faces on an edge of
    // that wall belong together is a tie, decided by rounding noise, so the turns below
    // cover both outcomes: sometimes the sheets stay joined with four faces on each edge.
    let mut stuck = 0;
    for right_first in [false, true] {
        for k in 0..12 {
            let mesh = turned(
                slit_u(right_first),
                0.3 + 0.37 * k as f64,
                0.2 + 0.61 * k as f64,
            );
            stuck += usize::from(four_face_edges(mesh.clone()) > 0);
            let dir = TestDir::new(&format!("color-arms-{right_first}-{k}"));
            fixture(&dir, &mesh, false);
            let r = split_value(&dir, json!({})).unwrap();
            assert_eq!(r.parts.len(), 2, "turn {k}: {:?}", r.warnings);
            assert!(r.parts.iter().all(|p| p.watertight && !p.mixed), "turn {k}");
            assert!((total_volume(&r) - 6000.0).abs() < 1e-6, "turn {k}");
            for part in &r.parts {
                assert!((part.volume_mm3 - 3000.0).abs() < 1e-6, "turn {k}");
            }
            assert!(
                !r.warnings
                    .iter()
                    .any(|w| w == "unsplit_component" || w == "mixed_parts"),
                "turn {k}: {:?}",
                r.warnings
            );
        }
    }
    // Without such turns the test would pass without the fix as well.
    assert!(stuck > 0, "no turn left an edge with four faces");
}
