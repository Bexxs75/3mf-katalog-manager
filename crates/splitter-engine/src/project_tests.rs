use super::*;
use splitter_3mf::{model::TriColumn, Document};
use splitter_protocol::{CutPartInfo, CutPlaneArgs};
use std::collections::{BTreeMap, BTreeSet};

fn plane() -> serde_json::Value {
    json!([{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]}])
}

fn execute(
    dir: &TestDir,
    input: &std::path::Path,
    format: Option<&str>,
    planes: serde_json::Value,
) -> CutPlaneResult {
    let request = Request {
        id: 2,
        cmd: "cut_plane".into(),
        args: json!({
            "input": input, "outputDir": dir.0.join("out"), "outputFormat": format, "planes": planes,
        }),
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&request)),
        Config::default(),
        Some(2),
    );
    let Message::Result { data, .. } = messages.last().unwrap() else {
        panic!("{messages:?}")
    };
    serde_json::from_value(data.clone()).unwrap()
}

fn painted_doc(two: bool) -> Document {
    let mesh = crate::project::to_shared(&layered_box(1));
    let objects = if two {
        vec![("Left", &mesh), ("Right", &mesh)]
    } else {
        vec![("Painted", &mesh)]
    };
    let mut doc = Document::from_meshes(&objects).unwrap();
    let root = doc.root_model_path().to_owned();
    for object in doc.model_mut(&root).unwrap().objects_mut() {
        let mesh = object.mesh_mut().unwrap();
        // Split every source triangle into two colours, exercising the real paint tree.
        mesh.tri_columns.push(TriColumn::from_values(
            "paint_color",
            (0..mesh.triangles.len()).map(|_| Some("481")),
        ));
    }
    doc
}

fn assert_pairs(parts: &[CutPartInfo]) {
    for part in parts {
        for cap in &part.caps {
            let pair = cap.pair.as_ref().expect("each cap has a neighbour");
            let other = parts
                .iter()
                .find(|p| p.part_id.as_ref() == Some(&pair.part_id))
                .expect("part exists");
            let opposite = other
                .caps
                .iter()
                .find(|c| c.cap_id == pair.cap_id)
                .expect("cap exists");
            assert_eq!(
                opposite.pair.as_ref().unwrap().part_id,
                *part.part_id.as_ref().unwrap()
            );
            assert_eq!(opposite.pair.as_ref().unwrap().cap_id, cap.cap_id);
            assert!((cap.area_mm2 - opposite.area_mm2).abs() < 1e-7);
            for k in 0..3 {
                assert!((cap.centroid[k] - opposite.centroid[k]).abs() < 1e-7);
                assert!((cap.normal[k] + opposite.normal[k]).abs() < 1e-7);
            }
        }
    }
}

#[test]
fn painted_project_conserves_exterior_colour_area_and_input_bytes() {
    let dir = TestDir::new("painted-project");
    let input = dir.0.join("painted.3mf");
    let source = painted_doc(false).write().unwrap();
    std::fs::write(&input, &source).unwrap();
    let result = execute(&dir, &input, None, plane());
    assert_eq!(result.parts.len(), 2);
    assert!(result.run_id.is_some());
    assert_pairs(&result.parts);
    let mut areas = BTreeMap::<u32, f64>::new();
    for part in &result.parts {
        assert!(part.file.ends_with(".3mf"));
        assert!(part.watertight);
        let doc =
            Document::read(&std::fs::read(dir.0.join("out").join(&part.file)).unwrap()).unwrap();
        let origins = splitter_3mf::origin::origin_parts(&doc).unwrap();
        assert_eq!(origins.len(), 1);
        let record = origins[0].record.as_ref().unwrap();
        assert_eq!(record.count, 2);
        assert!(record.model.starts_with(result.run_id.as_ref().unwrap()));
        let mesh = &origins[0].mesh;
        let mut part_areas = BTreeMap::<u32, f64>::new();
        for (i, t) in mesh.triangles.iter().enumerate() {
            // Newly created caps add surface area; compare only inherited exterior.
            if t.iter()
                .all(|&v| (mesh.positions[v as usize][2] - 5.0).abs() < 1e-8)
            {
                continue;
            }
            *part_areas.entry(mesh.tri_attr[i]).or_default() += mesh.triangle_area(i);
        }
        assert!(part_areas[&1] > 0.0 && part_areas[&2] > 0.0);
        for (colour, area) in part_areas {
            *areas.entry(colour).or_default() += area;
        }
    }
    assert!((areas[&1] - 300.0).abs() < 1e-6, "{areas:?}");
    assert!((areas[&2] - 300.0).abs() < 1e-6, "{areas:?}");
    assert_eq!(std::fs::read(&input).unwrap(), source);
}

#[test]
fn multi_object_bambu_project_preserves_settings_placement_and_origins() {
    let dir = TestDir::new("multi-project");
    let mut doc = painted_doc(true);
    let root = doc.root_model_path().to_owned();
    let translations = ["1 0 0 0 1 0 0 0 1 15 20 0", "1 0 0 0 1 0 0 0 1 45 20 0"];
    for (item, t) in doc
        .model_mut(&root)
        .unwrap()
        .build_mut()
        .elements_mut()
        .zip(translations)
    {
        item.set_attr("transform", t);
    }
    let settings = br##"{"filament_colour":["#FF0000","#0000FF"],"layer_height":"0.16","printable_area":["0x0","256x0","256x256","0x256"]}"##;
    doc.package
        .set("Metadata/project_settings.config", settings.to_vec());
    doc.package
        .set("Auxiliaries/cover.png", b"cover bytes".to_vec());
    doc.package.set("Metadata/model_settings.config", br#"<config>
      <object id="1"><metadata key="name" value="Left"/><metadata key="extruder" value="1"/><metadata key="wall_loops" value="3"/></object>
      <object id="2"><metadata key="name" value="Right"/><metadata key="extruder" value="2"/><metadata key="wall_loops" value="4"/></object>
      <plate><metadata key="plater_id" value="1"/><model_instance><metadata key="object_id" value="1"/><metadata key="instance_id" value="0"/></model_instance><model_instance><metadata key="object_id" value="2"/><metadata key="instance_id" value="0"/></model_instance></plate>
    </config>"#.to_vec());
    let input = dir.0.join("multi.3mf");
    let bytes = doc.write().unwrap();
    std::fs::write(&input, &bytes).unwrap();
    let result = execute(&dir, &input, None, plane());
    assert_eq!(result.parts.len(), 4);
    assert_pairs(&result.parts);
    let files: BTreeSet<_> = result.parts.iter().map(|p| &p.file).collect();
    assert_eq!(files.len(), 2);
    for file in files {
        let output = Document::read(&std::fs::read(dir.0.join("out").join(file)).unwrap()).unwrap();
        assert_eq!(
            output
                .package
                .get("Metadata/project_settings.config")
                .unwrap(),
            settings
        );
        assert_eq!(
            output.package.get("Auxiliaries/cover.png").unwrap(),
            b"cover bytes"
        );
        let builds = output.build_objects().unwrap();
        assert_eq!(builds.len(), 2);
        let origins = splitter_3mf::origin::origin_parts(&output).unwrap();
        let settings = output.model_settings().unwrap().unwrap();
        for (index, name) in ["Left", "Right"].iter().enumerate() {
            let build = builds
                .iter()
                .find(|b| b.name.as_deref() == Some(name))
                .unwrap();
            assert_eq!(
                build.transform,
                splitter_3mf::transform::Transform::parse(translations[index]).unwrap()
            );
            assert_eq!(build.plate, Some(1));
            assert_eq!(build.extruder, Some(index as u32 + 1));
            let origin = origins
                .iter()
                .find(|o| o.object_id == build.object_id)
                .unwrap()
                .record
                .as_ref()
                .unwrap();
            assert_eq!(origin.count, 2);
            assert!(origin.model.ends_with(&format!("/{}", index + 1)));
            assert_eq!(origin.source_object.as_deref(), Some(*name));
            let object = settings.object(build.object_id).unwrap();
            assert!(object
                .metadata
                .contains(&("wall_loops".into(), (index + 3).to_string())));
        }
        assert_eq!(settings.plates[0].instances.len(), 2);
        let (_, info) = splitter_3mf::split::read_part_origins(&output)
            .unwrap()
            .unwrap();
        assert_eq!(info.len(), 2);
    }
    assert_eq!(std::fs::read(input).unwrap(), bytes);
}

#[test]
fn disconnected_cap_regions_are_separate_and_reciprocally_paired() {
    let dir = TestDir::new("two-caps");
    let mut mesh = layered_box(1);
    let other = layered_box(1);
    let offset = mesh.positions.len() as u32;
    mesh.positions
        .extend(other.positions.iter().map(|p| [p[0] + 20.0, p[1], p[2]]));
    mesh.triangles
        .extend(other.triangles.iter().map(|t| t.map(|v| v + offset)));
    mesh.tri_attr.resize(mesh.triangles.len(), 0);
    let input = dir.0.join("disconnected.stl");
    write_stl(&input, &mesh);
    let result = execute(&dir, &input, None, plane());
    assert_eq!(result.parts.len(), 2);
    for part in &result.parts {
        assert_eq!(part.caps.len(), 2);
        for cap in &part.caps {
            assert!((cap.area_mm2 - 100.0).abs() < 1e-7);
        }
    }
    assert_pairs(&result.parts);
}

#[test]
fn caps_are_remeasured_and_paired_after_a_later_cut() {
    let dir = TestDir::new("cap-second-cut");
    let input = dir.0.join("cube.stl");
    write_stl(&input, &layered_box(1));
    let result = execute(
        &dir,
        &input,
        None,
        json!([
            {"origin":[0,0,5],"normal":[0,0,1]}, {"origin":[5,0,0],"normal":[1,0,0]}
        ]),
    );
    assert_eq!(result.parts.len(), 4);
    for part in &result.parts {
        assert_eq!(part.caps.len(), 2);
        for cap in &part.caps {
            assert!((cap.area_mm2 - 50.0).abs() < 1e-7);
        }
    }
    assert_pairs(&result.parts);
}

#[test]
fn obj_box_cuts_at_preview_height() {
    let dir = TestDir::new("obj-axes");
    let input = dir.0.join("box.obj");
    std::fs::write(&input, include_bytes!("../../test-data/axis-box.obj.txt")).unwrap();
    let result = execute(&dir, &input, None, plane());
    assert_eq!(result.parts.len(), 2);
    for part in result.parts {
        let z = if part.sides == [1] { 5.0 } else { 0.0 };
        assert_eq!(part.bbox_min, [0.0, -3.0, z]);
        assert_eq!(part.bbox_max, [6.0, 0.0, z + 5.0]);
        assert!(part.watertight && (part.volume_mm3 - 90.0).abs() < 1e-6);
    }
}

#[test]
fn obj_input_and_explicit_output_formats_work() {
    for (label, extension, format) in [
        ("obj-default", "obj", None),
        ("stl-3mf", "stl", Some("3mf")),
        ("3mf-stl", "3mf", Some("stl")),
    ] {
        let dir = TestDir::new(label);
        let input = dir.0.join(format!("source.{extension}"));
        match extension {
            "obj" => {
                splitter_mesh::io::write_obj(
                    &crate::project::to_shared(&layered_box(1)),
                    std::fs::File::create(&input).unwrap(),
                )
                .unwrap();
            }
            "stl" => write_stl(&input, &layered_box(1)),
            _ => std::fs::write(&input, painted_doc(false).write().unwrap()).unwrap(),
        }
        let before = std::fs::read(&input).unwrap();
        let result = execute(&dir, &input, format, plane());
        assert_eq!(result.parts.len(), 2);
        for part in result.parts {
            assert!(part.file.ends_with(format.unwrap_or("stl")));
        }
        assert_eq!(std::fs::read(&input).unwrap(), before);
    }
}

struct CancelOnWrite {
    cancel: Arc<AtomicBool>,
    after: u64,
    output: std::path::PathBuf,
    saw_files: Arc<AtomicBool>,
}
impl Write for CancelOnWrite {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Ok(Message::Progress { progress, .. }) = serde_json::from_slice(bytes) {
            if progress.stage == "write" && progress.done >= self.after {
                self.saw_files.store(
                    std::fs::read_dir(&self.output).unwrap().count() > 0,
                    Ordering::Relaxed,
                );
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
fn cancellation_at_write_start_and_after_output_rolls_back() {
    for (label, after) in [("write-start", 0), ("write-complete", 2)] {
        let dir = TestDir::new(label);
        let input = dir.0.join("painted.3mf");
        let bytes = painted_doc(false).write().unwrap();
        std::fs::write(&input, &bytes).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let saw_files = Arc::new(AtomicBool::new(false));
        let out = Out {
            writer: Arc::new(Mutex::new(Box::new(CancelOnWrite {
                cancel: cancel.clone(),
                after,
                output: dir.0.join("out"),
                saw_files: saw_files.clone(),
            }))),
            broken: Arc::new(AtomicBool::new(false)),
        };
        let mut progress = ProgressSink {
            out: &out,
            id: 2,
            stage: "read",
            last: None,
        };
        let args: CutPlaneArgs = serde_json::from_value(
            json!({"input": input, "outputDir": dir.0.join("out"), "planes": plane()}),
        )
        .unwrap();
        let error = jobs::cut_plane(
            args,
            geometry::backend().unwrap(),
            DEFAULT_MAX_FILE_BYTES,
            &cancel,
            &mut progress,
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorKind::Cancelled);
        assert_eq!(saw_files.load(Ordering::Relaxed), after > 0);
        assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        assert_eq!(std::fs::read(&input).unwrap(), bytes);
    }
}

#[test]
fn transformed_project_cuts_in_world_space_and_exports_in_object_space() {
    let dir = TestDir::new("world-transform");
    let mut doc = painted_doc(false);
    let root = doc.root_model_path().to_owned();
    // Mirror X, scale Y, and translate Z. World cap area is 200 mm².
    let transform =
        splitter_3mf::transform::Transform::parse("-1 0 0 0 2 0 0 0 1 30 40 7").unwrap();
    doc.model_mut(&root)
        .unwrap()
        .build_mut()
        .elements_mut()
        .next()
        .unwrap()
        .set_attr("transform", "-1 0 0 0 2 0 0 0 1 30 40 7");
    let input = dir.0.join("transformed.3mf");
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    let result = execute(
        &dir,
        &input,
        None,
        json!([{"origin":[0,0,12],"normal":[0,0,1]}]),
    );
    assert_pairs(&result.parts);
    for part in result.parts {
        assert!((part.volume_mm3 - 1000.0).abs() < 1e-7);
        assert!((part.caps[0].area_mm2 - 200.0).abs() < 1e-7);
        for (a, b) in part.caps[0].centroid.into_iter().zip([25.0, 50.0, 12.0]) {
            assert!((a - b).abs() < 1e-8);
        }
        let doc =
            Document::read(&std::fs::read(dir.0.join("out").join(part.file)).unwrap()).unwrap();
        let object = &doc.build_objects().unwrap()[0];
        assert_eq!(object.transform, transform);
        let mesh = doc.resolve_object(object.object_id).unwrap().mesh;
        assert!(mesh
            .positions
            .iter()
            .all(|p| p[2] >= -1e-8 && p[2] <= 10.0 + 1e-8));
        assert!((mesh.signed_volume() - 500.0).abs() < 1e-7);
    }
}

#[test]
fn object_missed_by_plane_occurs_only_in_its_own_side_file() {
    let dir = TestDir::new("uncut-object");
    let mut doc = painted_doc(true);
    let root = doc.root_model_path().to_owned();
    doc.model_mut(&root)
        .unwrap()
        .build_mut()
        .elements_mut()
        .nth(1)
        .unwrap()
        .set_attr("transform", "1 0 0 0 1 0 0 0 1 0 0 20");
    let input = dir.0.join("partly-cut.3mf");
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    let result = execute(&dir, &input, None, plane());
    assert_eq!(result.parts.len(), 3);
    let whole = result.parts.iter().find(|p| p.caps.is_empty()).unwrap();
    // `object_id` is the id inside the written file, not the source's.
    assert!(whole.object_id.is_some());
    assert_eq!(whole.sides, [1]);
    for part in result.parts.iter().filter(|p| !p.caps.is_empty()) {
        let doc =
            Document::read(&std::fs::read(dir.0.join("out").join(&part.file)).unwrap()).unwrap();
        assert_eq!(
            doc.build_objects().unwrap().len(),
            if part.sides == [1] { 2 } else { 1 }
        );
    }
}

/// Exporters bridge two vertices at the same place with zero-area triangles. Reading paint welds
/// the vertices, which leaves triangles with a repeated corner; they must not make a closed part
/// that no plane touches look open, and a missing triangle must still be found.
#[test]
fn uncut_painted_part_with_zero_area_triangles_is_closed_unless_a_triangle_is_missing() {
    for (label, open) in [("bridged-closed", false), ("bridged-open", true)] {
        let mut bridged = crate::project::to_shared(&layered_box(1));
        let [b, p, q] = bridged.triangles[0];
        let twin = bridged.positions.len() as u32;
        bridged.positions.push(bridged.positions[b as usize]);
        bridged.triangles[0] = [twin, p, q];
        bridged.triangles.extend([[b, p, twin], [b, twin, q]]);
        if open {
            bridged.triangles.remove(5);
        }
        bridged.tri_attr = vec![0; bridged.triangles.len()];

        let cut = crate::project::to_shared(&layered_box(1));
        let mut doc = Document::from_meshes(&[("Cut", &cut), ("Uncut", &bridged)]).unwrap();
        let root = doc.root_model_path().to_owned();
        let model = doc.model_mut(&root).unwrap();
        for object in model.objects_mut() {
            let mesh = object.mesh_mut().unwrap();
            mesh.tri_columns.push(TriColumn::from_values(
                "paint_color",
                (0..mesh.triangles.len()).map(|_| Some("4")),
            ));
        }
        model
            .build_mut()
            .elements_mut()
            .nth(1)
            .unwrap()
            .set_attr("transform", "1 0 0 0 1 0 0 0 1 0 0 20");
        let dir = TestDir::new(label);
        let input = dir.0.join("bridged.3mf");
        std::fs::write(&input, doc.write().unwrap()).unwrap();

        let result = execute(&dir, &input, None, plane());
        assert_eq!(result.parts.len(), 3);
        for part in &result.parts {
            let uncut = part.caps.is_empty();
            assert_eq!(part.watertight, !(uncut && open), "{label}: {part:?}");
        }
    }
}

#[test]
fn invalid_paint_and_instancing_are_reported_without_output() {
    for label in ["invalid-paint", "multiple-instances"] {
        let dir = TestDir::new(label);
        let mut doc = painted_doc(false);
        let root = doc.root_model_path().to_owned();
        let model = doc.model_mut(&root).unwrap();
        if label == "invalid-paint" {
            model
                .objects_mut()
                .next()
                .unwrap()
                .mesh_mut()
                .unwrap()
                .tri_columns[0]
                .set(0, Some("XYZ"));
        } else {
            model.build_mut().push(
                splitter_3mf::xml::XmlElement::new("item")
                    .with("objectid", "1")
                    .with("transform", "1 0 0 0 1 0 0 0 1 0 0 20"),
            );
        }
        let input = dir.0.join("bad.3mf");
        let bytes = doc.write().unwrap();
        std::fs::write(&input, &bytes).unwrap();
        let (_, messages) = run_until(
            &cut_request(&input, &dir.0.join("out"), plane()),
            Config::default(),
            Some(2),
        );
        let Message::Error { error, .. } = messages.last().unwrap() else {
            panic!("{messages:?}")
        };
        assert_eq!(
            error.code,
            if label == "invalid-paint" {
                ErrorKind::MeshUnreadable
            } else {
                ErrorKind::Unsupported
            }
        );
        assert!(!serde_json::to_string(error)
            .unwrap()
            .contains(input.to_str().unwrap()));
        assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
        assert_eq!(std::fs::read(input).unwrap(), bytes);
    }
}

struct OccupySecondOutput(std::path::PathBuf);
impl Write for OccupySecondOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Ok(Message::Progress { progress, .. }) = serde_json::from_slice(bytes) {
            if progress.stage == "write" && progress.done == 0 {
                std::fs::write(self.0.join("part-02.stl"), b"belongs to someone else")?;
            }
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_failure_removes_own_files_but_keeps_competing_file() {
    let dir = TestDir::new("write-collision");
    let input = dir.0.join("cube.stl");
    write_stl(&input, &layered_box(1));
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(OccupySecondOutput(dir.0.join("out"))))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut progress = ProgressSink {
        out: &out,
        id: 2,
        stage: "read",
        last: None,
    };
    let args: CutPlaneArgs = serde_json::from_value(
        json!({"input": input, "outputDir": dir.0.join("out"), "planes": plane()}),
    )
    .unwrap();
    let error = jobs::cut_plane(
        args,
        geometry::backend().unwrap(),
        DEFAULT_MAX_FILE_BYTES,
        &AtomicBool::new(false),
        &mut progress,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorKind::Io);
    assert!(!dir.0.join("out/part-01.stl").exists());
    assert_eq!(
        std::fs::read(dir.0.join("out/part-02.stl")).unwrap(),
        b"belongs to someone else"
    );
}

#[test]
fn unpainted_subtriangles_inherit_volume_filament_and_orca_high_states_roundtrip() {
    let mut doc = painted_doc(false);
    let root = doc.root_model_path().to_owned();
    doc.package.set("Metadata/model_settings.config", br#"<config><object id="1"><metadata key="extruder" value="1"/><part id="1" subtype="normal_part"><metadata key="extruder" value="2"/></part></object></config>"#.to_vec());
    {
        let data = doc
            .model_mut(&root)
            .unwrap()
            .objects_mut()
            .next()
            .unwrap()
            .mesh_mut()
            .unwrap();
        data.tri_columns[0] = TriColumn::from_values(
            "paint_color",
            (0..data.triangles.len()).map(|_| Some("401")),
        );
    }
    let object = &doc.build_objects().unwrap()[0];
    let mesh = crate::project::painted_mesh(&doc, object).unwrap();
    let shared = crate::project::to_shared(&mesh);
    let colour_area = |colour| {
        shared
            .tri_attr
            .iter()
            .enumerate()
            .filter(|(_, a)| **a == colour)
            .map(|(i, _)| shared.triangle_area(i))
            .sum::<f64>()
    };
    assert!((colour_area(1) - 300.0).abs() < 1e-7);
    assert!((colour_area(2) - 300.0).abs() < 1e-7);
    doc.model_mut(&root)
        .unwrap()
        .set_metadata("Application", "OrcaSlicer");
    {
        let data = doc
            .model_mut(&root)
            .unwrap()
            .objects_mut()
            .next()
            .unwrap()
            .mesh_mut()
            .unwrap();
        data.tri_columns[0] = TriColumn::from_values(
            "paint_color",
            (0..data.triangles.len()).map(|_| Some("FFC")),
        );
    }
    let mesh = crate::project::painted_mesh(&doc, object).unwrap();
    assert!(mesh.tri_attr.iter().all(|&a| a == 33));
    let part = crate::project::split_part(&doc, object, &mesh).unwrap();
    assert!(part.columns[0].iter().all(|code| code == Some("FFC")));
}
