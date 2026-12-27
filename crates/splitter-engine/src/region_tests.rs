//! Cut planes with a bounded cut face (`region`) through the protocol layer.

use super::*;
#[cfg(feature = "manifold")]
use splitter_3mf::Document;
use splitter_protocol::{CutPlaneArgs, FEATURE_CUT_REGION};

fn call(args: serde_json::Value) -> Result<serde_json::Value, EngineError> {
    let request = Request {
        id: 2,
        cmd: "cut_plane".into(),
        args,
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&request)),
        Config::default(),
        Some(2),
    );
    match messages.last().unwrap() {
        Message::Result { data, .. } => Ok(data.clone()),
        Message::Error { error, .. } => Err(error.clone()),
        other => panic!("{other:?}"),
    }
}

/// Block 40 x 40 x 10 with two pins (radius 5, height 10) at x = 10 and x = 30.
#[cfg(feature = "manifold")]
fn block_with_two_pins() -> splitter_mesh::Mesh {
    use splitter_kernel::{BoolOp, KernelChoice, Splitter};
    use splitter_testkit::models;
    let mut m = models::cuboid([40.0, 40.0, 10.0]);
    for x in [10.0, 30.0] {
        let mut pin = models::cylinder(5.0, 10.0, 48);
        for p in &mut pin.positions {
            *p = [p[0] + x, p[1] + 20.0, p[2] + 10.0];
        }
        m = Splitter::new(KernelChoice::Manifold)
            .boolean(&m, &pin, BoolOp::Union)
            .unwrap()
            .mesh;
    }
    m
}

fn region_request(input: &std::path::Path, out: &std::path::Path, x: f64) -> serde_json::Value {
    // normal +z: u = +y, v = -x (see `CutRegion`)
    json!({
        "input": input, "outputDir": out,
        "planes": [{
            "origin": [0.0, 0.0, 10.0], "normal": [0.0, 0.0, 1.0],
            "region": {"shape": "circle", "radius": 8.0, "centerU": 20.0, "centerV": -x}
        }]
    })
}

#[test]
fn the_engine_lists_the_cut_region_feature_exactly_when_it_can_serve_it() {
    let caps = call_caps();
    let listed = caps["features"]
        .as_array()
        .unwrap()
        .contains(&json!(FEATURE_CUT_REGION));
    assert_eq!(listed, cfg!(feature = "manifold"));
}

fn call_caps() -> serde_json::Value {
    let request = Request {
        id: 2,
        cmd: "capabilities".into(),
        args: json!({}),
    };
    let (_, messages) = run_until(
        &format!("{HELLO}\n{}", encode_line(&request)),
        Config::default(),
        Some(2),
    );
    let Message::Result { data, .. } = messages.last().unwrap() else {
        panic!("{messages:?}")
    };
    data.clone()
}

#[test]
fn an_invalid_region_is_refused_before_any_work() {
    let dir = TestDir::new("region-invalid");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(2));
    for region in [
        json!({"shape": "circle", "radius": 0.0}),
        json!({"shape": "circle", "radius": -1.0}),
        json!({"shape": "circle", "radius": 1e9}),
        json!({"shape": "rect", "width": 5.0, "height": 0.0}),
        json!({"shape": "rect", "width": 5.0, "height": 5.0, "centerU": 1e12}),
        json!({"shape": "rect", "width": 5.0, "height": 5.0, "rotationDeg": 1e12}),
    ] {
        let args = json!({"input": input, "outputDir": dir.0.join("out"), "planes": [
            {"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0], "region": region}]});
        let error = call(args).unwrap_err();
        assert_eq!(error.code, ErrorKind::InvalidPlane, "{region}");
        assert_eq!(error.detail.as_deref(), Some("invalid_region"));
    }
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
}

#[test]
fn a_backend_without_the_ability_refuses_a_region_instead_of_ignoring_it() {
    let dir = TestDir::new("region-stub");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(2));
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(std::io::sink()))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut sink = ProgressSink {
        out: &out,
        id: 2,
        stage: "read",
        last: None,
    };
    let args: CutPlaneArgs = serde_json::from_value(json!({
        "input": input, "outputDir": dir.0.join("out"),
        "planes": [{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0],
                    "region": {"shape": "circle", "radius": 3.0}}]
    }))
    .unwrap();
    let error = jobs::cut_plane(
        args,
        &geometry::stub::StubBackend,
        DEFAULT_MAX_FILE_BYTES,
        &cancel,
        &mut sink,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorKind::Unsupported);
    assert_eq!(error.detail.as_deref(), Some("cut_region"));
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
}

/// Without Manifold the real backend refuses as well.
#[cfg(not(feature = "manifold"))]
#[test]
fn the_kernel_backend_without_manifold_refuses_a_region() {
    let dir = TestDir::new("region-no-manifold");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(2));
    let error = call(region_request(&input, &dir.0.join("out"), 5.0)).unwrap_err();
    assert_eq!(error.code, ErrorKind::Unsupported);
}

/// Old requests (no `region`) behave as before.
#[test]
fn a_request_without_region_still_cuts_the_whole_model() {
    let dir = TestDir::new("region-old");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(4));
    let data = call(json!({"input": input, "outputDir": dir.0.join("out"),
        "planes": [{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]}]}))
    .unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.parts.len(), 2);
    for part in &result.parts {
        assert!(part.watertight && (part.volume_mm3 - 500.0).abs() < 1e-6);
    }
}

#[cfg(feature = "manifold")]
fn check_pin_result(result: &CutPlaneResult) {
    assert!(result.exact && result.capped);
    assert_eq!(result.parts.len(), 2, "{result:?}");
    let pin = 0.5 * 48.0 * 25.0 * (std::f64::consts::TAU / 48.0).sin() * 10.0;
    let (front, back) = (&result.parts[0], &result.parts[1]);
    assert_eq!(front.sides, vec![1]);
    assert_eq!(back.sides, vec![-1]);
    assert!(front.watertight && back.watertight);
    assert!((front.volume_mm3 - pin).abs() < 1e-6 * pin, "{front:?}");
    assert!(
        (back.volume_mm3 - (16000.0 + pin)).abs() < 1e-6 * 16000.0,
        "{back:?}"
    );
    assert!(front.bbox_min[2] >= 10.0 - 1e-9 && front.bbox_min[0] > 24.0);
    // one pair of cut faces, equally large, matched to each other
    assert_eq!(front.caps.len(), 1);
    assert_eq!(back.caps.len(), 1);
    assert!((front.caps[0].area_mm2 - back.caps[0].area_mm2).abs() < 1e-6);
    assert_eq!(
        front.caps[0].pair.as_ref().unwrap().part_id,
        *back.part_id.as_ref().unwrap()
    );
}

#[cfg(feature = "manifold")]
#[test]
fn a_region_takes_one_pin_out_of_an_stl_and_a_3mf_model() {
    let mesh = block_with_two_pins();
    for extension in ["stl", "3mf"] {
        let dir = TestDir::new(&format!("region-{extension}"));
        let input = dir.0.join(format!("model.{extension}"));
        if extension == "stl" {
            write_stl(&input, &project::from_shared(mesh.clone()));
        } else {
            let doc = Document::from_meshes(&[("Pins", &mesh)]).unwrap();
            std::fs::write(&input, doc.write().unwrap()).unwrap();
        }
        let data = call(region_request(&input, &dir.0.join("out"), 30.0)).unwrap();
        let result: CutPlaneResult = serde_json::from_value(data).unwrap();
        check_pin_result(&result);
        // the output files are what the result says
        for part in &result.parts {
            assert!(part
                .file
                .ends_with(if extension == "stl" { ".stl" } else { ".3mf" }));
            assert!(dir.0.join("out").join(&part.file).is_file());
        }
    }
}

#[cfg(feature = "manifold")]
#[test]
fn a_region_over_empty_plane_is_nothing_to_cut() {
    let dir = TestDir::new("region-miss");
    let input = dir.0.join("model.stl");
    write_stl(&input, &project::from_shared(block_with_two_pins()));
    // between the pins: no material above the plane there
    let mut request = region_request(&input, &dir.0.join("out"), 20.0);
    request["planes"][0]["region"]["radius"] = json!(3.0);
    let error = call(request).unwrap_err();
    assert_eq!(error.code, ErrorKind::NothingToCut);
    assert_eq!(error.message_key, "splitterErrNothingToCut");
    assert_eq!(std::fs::read_dir(dir.0.join("out")).unwrap().count(), 0);
}

#[cfg(feature = "manifold")]
#[test]
fn only_enclosed_skips_a_crossing_section_and_reports_it() {
    let dir = TestDir::new("region-enclosed");
    let input = dir.0.join("model.stl");
    write_stl(&input, &project::from_shared(block_with_two_pins()));
    let plane = |only_enclosed: bool, x_center: f64| {
        let mut region = json!({"shape": "rect", "width": 30.0, "height": 30.0,
            "centerU": 20.0, "centerV": x_center});
        if only_enclosed {
            region["onlyEnclosed"] = json!(true);
        }
        json!({"input": input, "outputDir": dir.0.join("out"), "planes": [
            {"origin": [0.0, 0.0, 10.0], "normal": [0.0, 0.0, 1.0], "region": region}]})
    };
    // x from 0 to 30 (v = -x): pin at x = 10 inside, pin at x = 30 half covered.
    // Variant A: only the first pin, one section skipped.
    let data = call(plane(true, -15.0)).unwrap();
    assert_eq!(data["skippedSections"], json!(1));
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.skipped_sections, 1);
    assert_eq!(result.parts.len(), 2);
    let pin = 0.5 * 48.0 * 25.0 * (std::f64::consts::TAU / 48.0).sin() * 10.0;
    assert!((result.parts[0].volume_mm3 - pin).abs() < 1e-6 * pin);
    for part in &result.parts {
        assert!(part.watertight);
        std::fs::remove_file(dir.0.join("out").join(&part.file)).unwrap();
    }
    // Variant B (flag absent): the half pin is sliced along, nothing skipped, key omitted.
    let data = call(plane(false, -15.0)).unwrap();
    assert!(data.get("skippedSections").is_none());
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.skipped_sections, 0);
    assert!(result.parts[0].volume_mm3 > 1.4 * pin && result.parts[0].volume_mm3 < 1.6 * pin);
    for part in &result.parts {
        std::fs::remove_file(dir.0.join("out").join(&part.file)).unwrap();
    }
    // Everything crosses: nothing to cut, the error says how many sections were skipped.
    let error = call(
        json!({"input": input, "outputDir": dir.0.join("out"), "planes": [
        {"origin": [0.0, 0.0, 10.0], "normal": [0.0, 0.0, 1.0],
         "region": {"shape": "circle", "radius": 3.0, "centerU": 20.0, "centerV": -30.0,
                    "onlyEnclosed": true}}]}),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorKind::NothingToCut);
    assert_eq!(error.message_key, "splitterErrNoEnclosedSection");
    assert_eq!(error.params.get("skipped").map(String::as_str), Some("1"));
}

#[cfg(feature = "manifold")]
fn two_cubes(dir: &TestDir) -> std::path::PathBuf {
    let cube = splitter_testkit::models::cuboid([10.0; 3]);
    let mut other = cube.clone();
    for p in &mut other.positions {
        p[0] += 20.0;
        p[2] += 10.0;
    }
    let input = dir.0.join("cubes.3mf");
    let doc = Document::from_meshes(&[("Cut", &cube), ("Whole", &other)]).unwrap();
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    input
}

#[cfg(feature = "manifold")]
#[test]
fn limited_cut_groups_the_untouched_cube_with_the_remainder() {
    let dir = TestDir::new("region-cubes");
    let data = call(
        json!({"input": two_cubes(&dir), "outputDir": dir.0.join("out"),
        "planes": [{"origin": [5,5,5], "normal": [0,0,1],
                    "region": {"shape": "circle", "radius": 8}}]}),
    )
    .unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.parts.len(), 3);
    let whole = result.parts.iter().find(|p| p.caps.is_empty()).unwrap();
    let rest = result
        .parts
        .iter()
        .find(|p| !p.caps.is_empty() && p.sides == [-1])
        .unwrap();
    assert_eq!(whole.file, rest.file);
    let doc = Document::read(&std::fs::read(dir.0.join("out").join(&rest.file)).unwrap()).unwrap();
    assert_eq!(doc.build_objects().unwrap().len(), 2);
}

#[cfg(feature = "manifold")]
#[test]
fn limited_cut_skipping_every_section_reports_nothing_to_cut_across_objects() {
    let dir = TestDir::new("region-skipped-cubes");
    let error = call(
        json!({"input": two_cubes(&dir), "outputDir": dir.0.join("out"),
        "planes": [{"origin": [5,5,5], "normal": [0,0,1],
                    "region": {"shape": "circle", "radius": 3, "onlyEnclosed": true}}]}),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorKind::NothingToCut);
    assert_eq!(error.message_key, "splitterErrNoEnclosedSection");
    assert_eq!(error.params.get("skipped").map(String::as_str), Some("1"));
}

#[cfg(feature = "manifold")]
#[test]
fn floating_cube_must_be_fully_inside_the_cut_face() {
    for (width, side) in [(None, 1), (Some(32), 1), (Some(29), -1)] {
        let dir = TestDir::new("floating-cube");
        let mut plane = json!({"origin": [15,5,5], "normal": [0,0,1]});
        if let Some(width) = width {
            plane["region"] =
                json!({"shape":"rect","width":12,"height":width,"centerV":0.5,"onlyEnclosed":true});
        }
        let data = call(
            json!({"input": two_cubes(&dir), "outputDir": dir.0.join("out"), "planes":[plane]}),
        )
        .unwrap();
        let result: CutPlaneResult = serde_json::from_value(data).unwrap();
        let whole = result.parts.iter().find(|p| p.caps.is_empty()).unwrap();
        assert_eq!(whole.sides, [side], "width {width:?}");
    }
}

#[cfg(feature = "manifold")]
#[test]
fn separate_rectangles_group_both_tops_and_both_remainders() {
    let dir = TestDir::new("two-faces");
    let cube = splitter_testkit::models::cuboid([10.0, 10.0, 40.0]);
    let mut other = cube.clone();
    for p in &mut other.positions {
        p[0] += 20.0;
    }
    let input = dir.0.join("boxes.3mf");
    let doc = Document::from_meshes(&[("Left", &cube), ("Right", &other)]).unwrap();
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    let face = |x: i32| json!({"origin":[x,5,20],"normal":[0,0,1],"region":{"shape":"rect","width":12,"height":12}});
    let data =
        call(json!({"input":input,"outputDir":dir.0.join("out"),"planes":[face(5),face(25)]}))
            .unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.parts.len(), 4);
    let (tops, rest): (Vec<_>, Vec<_>) = result.parts.iter().partition(|p| p.bbox_min[2] >= 20.0);
    assert_eq!(tops.len(), 2);
    assert_eq!(tops[0].file, tops[1].file);
    assert_eq!(rest[0].file, rest[1].file);
    assert_ne!(tops[0].file, rest[0].file);
}

#[cfg(feature = "manifold")]
#[test]
fn stacked_rectangles_write_four_files() {
    let dir = TestDir::new("stacked-faces");
    let cube = splitter_testkit::models::cuboid([10.0, 10.0, 40.0]);
    let input = dir.0.join("box.3mf");
    let doc = Document::from_meshes(&[("Box", &cube)]).unwrap();
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    let planes = [10,20,30].map(|z| json!({"origin":[5,5,z],"normal":[0,0,1],"region":{"shape":"rect","width":12,"height":12}}));
    let data = call(json!({"input":input,"outputDir":dir.0.join("out"),"planes":planes})).unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.parts.len(), 4);
    let files: std::collections::HashSet<_> = result.parts.iter().map(|p| &p.file).collect();
    assert_eq!(files.len(), 4);
}

#[cfg(feature = "manifold")]
#[test]
fn floating_shell_does_not_count_as_an_enclosed_section() {
    let dir = TestDir::new("region-floating-shell");
    let input = dir.0.join("cubes.stl");
    let cube = splitter_testkit::models::cuboid([10.0; 3]);
    let mut floating = cube.clone();
    for p in &mut floating.positions {
        p[0] += 20.0;
        p[2] += 10.0;
    }
    let mesh = splitter_mesh::merge(&[cube, floating]);
    write_stl(&input, &project::from_shared(mesh));
    let out = dir.0.join("out");
    let cut = |region: serde_json::Value| {
        call(json!({"input": input, "outputDir": out, "planes": [
            {"origin": [18,5,5], "normal": [0,0,1], "region": region}
        ]}))
    };
    for region in [
        json!({"shape":"circle", "radius":14, "onlyEnclosed":true}),
        json!({"shape":"rect", "width":12, "height":28, "onlyEnclosed":true}),
    ] {
        let error = cut(region).unwrap_err();
        assert_eq!(error.message_key, "splitterErrNoEnclosedSection");
        assert_eq!(error.params.get("skipped").map(String::as_str), Some("1"));
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    }
    let data = cut(json!({"shape":"circle", "radius":20, "onlyEnclosed":true})).unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.skipped_sections, 0);
    assert_eq!(result.parts.len(), 2);
    for part in result.parts {
        let expected = if part.sides == [1] { 1500.0 } else { 500.0 };
        assert!((part.volume_mm3 - expected).abs() < 1e-6);
    }
}

#[test]
fn watertight_matches_written_stl_when_rounding_joins_two_edges() {
    let dir = TestDir::new("rounded-edges");
    let input = dir.0.join("cubes.3mf");
    let cube = splitter_testkit::models::cuboid([10.0; 3]);
    let mut other = cube.clone();
    // Two distinct vertical edges coincide at STL precision.
    for p in &mut other.positions {
        p[0] += 10.0000001;
        p[1] += 10.0000001;
    }
    let mesh = splitter_mesh::merge(&[cube, other]);
    let doc = splitter_3mf::Document::from_meshes(&[("Cubes", &mesh)]).unwrap();
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    let out = dir.0.join("out");
    let data = call(json!({"input":input, "outputDir":out, "outputFormat":"stl",
        "planes":[{"origin":[0,0,5],"normal":[0,0,1]}]}))
    .unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.parts.len(), 2);
    for part in result.parts {
        let bytes = std::fs::read(out.join(&part.file)).unwrap();
        let written = mesh_io::read_stl(&bytes[..], bytes.len() as u64, &|| false).unwrap();
        let measured = mesh_io::measure(&written);
        assert!(!measured.watertight);
        assert_eq!(part.watertight, measured.watertight);
        assert!(part.bbox_max[0] > 20.0);
    }

    // The same gap survives the 3MF writer's full-precision coordinates.
    std::fs::create_dir(dir.0.join("project")).unwrap();
    let data = call(json!({"input":input, "outputDir":dir.0.join("project"),
        "planes":[{"origin":[0,0,5],"normal":[0,0,1]}]}))
    .unwrap();
    let result: CutPlaneResult = serde_json::from_value(data).unwrap();
    assert_eq!(result.parts.len(), 2);
    assert!(result.parts.iter().all(|part| part.watertight));
}
