use super::*;
use splitter_3mf::Document;
use splitter_protocol::{AnalyzeColorsResult, PaintApplyArgs, PaintApplyResult, PaintStroke};

const SETTINGS: &str = r##"{"filament_colour":["#FFFFFF"],"filament_type":["PLA"],"nozzle_temperature":["220"],"flush_volumes_matrix":["0"],"flush_volumes_vector":["140","140"],"printable_area":["0x0","256x0","256x256","0x256"]}"##;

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

fn apply(
    dir: &TestDir,
    input: &str,
    output: &str,
    strokes: Value,
    filaments: Value,
) -> PaintApplyResult {
    let data = match invoke(
        "paint_apply",
        json!({"input":dir.0.join(input),"output":dir.0.join(output),"strokes":strokes,"filaments":filaments}),
    ) {
        Message::Result { data, .. } => data,
        other => panic!("{other:?}"),
    };
    serde_json::from_value(data).unwrap()
}

fn error_detail(dir: &TestDir, args: Value) -> (ErrorKind, Option<String>) {
    let mut full = json!({"input":dir.0.join("in.3mf"),"output":dir.0.join("new.3mf")});
    full.as_object_mut()
        .unwrap()
        .extend(args.as_object().unwrap().clone());
    match invoke("paint_apply", full) {
        Message::Error { error, .. } => (error.code, error.detail),
        other => panic!("{other:?}"),
    }
}

/// 10 mm cube (8x8 grid per face), one filament, with or without Bambu project settings.
fn fixture(dir: &TestDir, settings: bool) -> Vec<u8> {
    let mesh = splitter_testkit::models::cuboid_grid([10.0, 10.0, 10.0], 8);
    let mut doc = Document::from_meshes(&[("Cube", &mesh)]).unwrap();
    if settings {
        doc.package.set(
            "Metadata/project_settings.config",
            SETTINGS.as_bytes().to_vec(),
        );
    }
    let bytes = doc.write().unwrap();
    std::fs::write(dir.0.join("in.3mf"), &bytes).unwrap();
    bytes
}

fn area(r: &PaintApplyResult, filament: u32) -> f64 {
    r.objects[0]
        .filaments
        .iter()
        .find(|f| f.filament == filament)
        .map_or(0.0, |f| f.area_mm2)
}

fn top_stroke() -> Value {
    json!({"mode":"height_range","color":2,"zMinMm":5.0,"zMaxMm":10.0})
}

#[test]
fn height_range_writes_new_file_colours_and_roundtrips() {
    let dir = TestDir::new("paint-height");
    let original = fixture(&dir, true);
    let r = apply(
        &dir,
        "in.3mf",
        "out.3mf",
        json!([top_stroke()]),
        json!([{"filament":2,"color":"#1e88e5"}]),
    );
    assert_eq!(std::fs::read(dir.0.join("in.3mf")).unwrap(), original);
    assert!(dir.0.join("out.3mf").exists());
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert!((area(&r, 2) - 300.0).abs() < 1.0, "{}", area(&r, 2));
    assert!((area(&r, 1) - 300.0).abs() < 1.0);
    let colours: Vec<_> = r.filaments.iter().map(|f| f.color.as_str()).collect();
    assert_eq!(colours, ["#FFFFFF", "#1E88E5"]);
    let doc = Document::read(&std::fs::read(dir.0.join("out.3mf")).unwrap()).unwrap();
    let settings = doc.project_settings().unwrap();
    for key in ["filament_colour", "filament_type", "nozzle_temperature"] {
        assert_eq!(
            settings.get(key).unwrap().as_array().unwrap().len(),
            2,
            "{key}"
        );
    }
    assert_eq!(
        settings
            .get("flush_volumes_matrix")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        4
    );
    // The painted output reads back as two colour areas.
    let analysis: AnalyzeColorsResult = serde_json::from_value(
        match invoke("analyze_colors", json!({"input":dir.0.join("out.3mf")})) {
            Message::Result { data, .. } => data,
            other => panic!("{other:?}"),
        },
    )
    .unwrap();
    assert_eq!(analysis.objects[0].island_count, 2);
    // painted 3MF -> engine -> 3MF
    let r2 = apply(
        &dir,
        "out.3mf",
        "out2.3mf",
        json!([{"mode":"height_range","color":3,"zMinMm":7.5,"zMaxMm":10.0}]),
        json!([{"filament":3,"color":"#E53935"}]),
    );
    assert!((area(&r2, 3) - 200.0).abs() < 1.0, "{}", area(&r2, 3));
    assert!((area(&r2, 2) - 100.0).abs() < 1.0);
    assert_eq!(r2.filaments.len(), 3);
    let doc = Document::read(&std::fs::read(dir.0.join("out2.3mf")).unwrap()).unwrap();
    assert_eq!(doc.filaments().len(), 3);
}

#[test]
fn brush_paints_a_round_spot_on_the_surface() {
    let dir = TestDir::new("paint-brush");
    fixture(&dir, true);
    let r = apply(
        &dir,
        "in.3mf",
        "out.3mf",
        json!([{"mode":"brush","color":2,"radiusMm":2.0,"path":[[5.0,5.0,10.0]],"normal":[0.0,0.0,1.0]}]),
        json!([{"filament":2,"color":"#1E88E5"}]),
    );
    let spot = area(&r, 2);
    let disc = std::f64::consts::PI * 4.0;
    assert!((spot - disc).abs() < 0.25 * disc, "{spot} vs {disc}");
    assert!((spot + area(&r, 1) - 600.0).abs() < 1e-6);
    // a stroke over a path colours a band: length 6 mm, radius 1 -> about 6*2 + pi
    let r = apply(
        &dir,
        "in.3mf",
        "out2.3mf",
        json!([{"mode":"brush","color":2,"radiusMm":1.0,"path":[[2.0,5.0,10.0],[8.0,5.0,10.0]]}]),
        json!([]),
    );
    let band = 6.0 * 2.0 + std::f64::consts::PI;
    assert!((area(&r, 2) - band).abs() < 0.25 * band, "{}", area(&r, 2));
}

#[test]
fn bucket_recolours_the_painted_region_and_smart_takes_one_side() {
    let dir = TestDir::new("paint-fill");
    fixture(&dir, true);
    let r = apply(
        &dir,
        "in.3mf",
        "p.3mf",
        json!([{"mode":"smart","color":2,"seed":[5.0,5.0,10.0],"normal":[0.0,0.0,1.0],"maxEdgeAngleDeg":10.0}]),
        json!([{"filament":2,"color":"#1E88E5"}]),
    );
    assert!((area(&r, 2) - 100.0).abs() < 1.0, "{}", area(&r, 2));
    // Bucket on a painted file: only the same-coloured connected area changes.
    let r = apply(
        &dir,
        "p.3mf",
        "q.3mf",
        json!([{"mode":"bucket","color":3,"seed":[5.0,5.0,10.0],"normal":[0.0,0.0,1.0]}]),
        json!([{"filament":3,"color":"#43A047"}]),
    );
    assert!((area(&r, 3) - 100.0).abs() < 1.0);
    assert_eq!(area(&r, 2), 0.0);
    assert!((area(&r, 1) - 500.0).abs() < 1.0);
    // Unpainted-looking surface: same colour as seed spreads over the 500 mm2 left.
    let r = apply(
        &dir,
        "q.3mf",
        "r.3mf",
        json!([{"mode":"bucket","color":4,"seed":[0.0,5.0,2.0],"normal":[-1.0,0.0,0.0]}]),
        json!([]),
    );
    assert!((area(&r, 4) - 500.0).abs() < 1.0);
}

#[test]
fn missing_seed_warns_once_and_plain_files_get_a_list() {
    let dir = TestDir::new("paint-warn");
    fixture(&dir, false);
    let miss = json!({"mode":"bucket","color":2,"seed":[500.0,5.0,5.0]});
    let r = apply(
        &dir,
        "in.3mf",
        "out.3mf",
        json!([miss, miss, top_stroke()]),
        json!([{"filament":2,"color":"#1E88E5"}]),
    );
    assert_eq!(r.warnings, ["seed_missed", "filament_list_created"]);
    assert!(area(&r, 2) > 0.0);
}

#[test]
fn plain_file_gets_a_filament_list_with_the_palette() {
    let dir = TestDir::new("paint-plain-list");
    fixture(&dir, false);
    let r = apply(
        &dir,
        "in.3mf",
        "out.3mf",
        json!([top_stroke(), {"mode":"height_range","color":3,"zMinMm":0.0,"zMaxMm":2.0}]),
        json!([{"filament":1,"color":"#d9d9d9"},{"filament":2,"color":"#1E88E5"},{"filament":3,"color":"#43A047"}]),
    );
    assert_eq!(r.warnings, ["filament_list_created"]);
    let colours: Vec<_> = r.filaments.iter().map(|f| f.color.as_str()).collect();
    assert_eq!(colours, ["#D9D9D9", "#1E88E5", "#43A047"]);
    let doc = Document::read(&std::fs::read(dir.0.join("out.3mf")).unwrap()).unwrap();
    // still a plain 3MF: the list alone does not make it a slicer project
    assert_eq!(doc.structure(), splitter_3mf::document::Structure::Core);
    assert_eq!(doc.filaments().len(), 3);
    assert_eq!(doc.filaments()[2].colour.as_deref(), Some("#43A047"));
    // painting the result again changes the new list like any project list
    let r2 = apply(
        &dir,
        "out.3mf",
        "out2.3mf",
        json!([{"mode":"height_range","color":4,"zMinMm":4.0,"zMaxMm":5.0}]),
        json!([{"filament":4,"color":"#E53935"}]),
    );
    assert!(r2.warnings.is_empty(), "{:?}", r2.warnings);
    assert_eq!(r2.filaments.len(), 4);
    assert_eq!(r2.filaments[3].color, "#E53935");
}

#[test]
fn bad_requests_and_existing_output() {
    let dir = TestDir::new("paint-errors");
    fixture(&dir, true);
    let nan = PaintApplyArgs {
        input: String::new(),
        output: String::new(),
        strokes: vec![PaintStroke::Brush {
            color: 1,
            radius_mm: 1.0,
            path: vec![[f64::NAN, 0.0, 0.0]],
            normal: None,
        }],
        filaments: vec![],
    };
    assert_eq!(
        ops_paint_apply::validate(&nan)
            .unwrap_err()
            .detail
            .as_deref(),
        Some("invalid_paint_strokes")
    );
    let bad = [
        json!({"strokes":[]}),
        json!({"strokes":[{"mode":"height_range","color":0,"zMinMm":1,"zMaxMm":2}]}),
        json!({"strokes":[{"mode":"height_range","color":33,"zMinMm":1,"zMaxMm":2}]}),
        json!({"strokes":[{"mode":"height_range","color":2,"zMinMm":2,"zMaxMm":2}]}),
        json!({"strokes":[{"mode":"brush","color":2,"radiusMm":0.0,"path":[[0,0,0]]}]}),
        json!({"strokes":[{"mode":"brush","color":2,"radiusMm":1.0,"path":[]}]}),
        json!({"strokes":[{"mode":"smart","color":2,"seed":[0,0,0],"maxEdgeAngleDeg":0.1}]}),
    ];
    for args in bad {
        assert_eq!(
            error_detail(&dir, args.clone()),
            (ErrorKind::BadRequest, Some("invalid_paint_strokes".into())),
            "{args}"
        );
    }
    for colour in ["1E88E5", "#1E88E", "#GG88E5", ""] {
        assert_eq!(
            error_detail(
                &dir,
                json!({"strokes":[top_stroke()],"filaments":[{"filament":2,"color":colour}]})
            ),
            (
                ErrorKind::BadRequest,
                Some("invalid_filament_colour".into())
            )
        );
    }
    assert_eq!(
        error_detail(
            &dir,
            json!({"strokes":[top_stroke()],"filaments":[{"filament":0,"color":"#FFFFFF"}]})
        )
        .1,
        Some("invalid_filament_colour".into())
    );
    assert!(!dir.0.join("new.3mf").exists());
    std::fs::write(dir.0.join("new.3mf"), b"x").unwrap();
    assert_eq!(
        error_detail(&dir, json!({"strokes":[top_stroke()]})),
        (ErrorKind::OutputUnusable, Some("output_exists".into()))
    );
    assert_eq!(std::fs::read(dir.0.join("new.3mf")).unwrap(), b"x");
}

#[test]
fn smart_angle_crosses_three_bands_over_small_steps() {
    // Same geometry as the preview/store regression: three flat bands, two 20° ramps.
    let dir = TestDir::new("paint-small-steps");
    let rise = 20_f64.to_radians().tan();
    let points = [
        (0.0, 0.0),
        (5.0, 0.0),
        (6.0, rise),
        (11.0, rise),
        (12.0, 2.0 * rise),
        (17.0, 2.0 * rise),
    ];
    let mesh = splitter_mesh::Mesh {
        positions: points
            .iter()
            .flat_map(|&(x, z)| [[x, 0.0, z], [x, 10.0, z]])
            .collect(),
        triangles: (0..5)
            .flat_map(|i| {
                let a = 2 * i;
                [[a, a + 2, a + 3], [a, a + 3, a + 1]]
            })
            .collect(),
        tri_attr: vec![1; 10],
    };
    let bytes = Document::from_meshes(&[("Steps", &mesh)])
        .unwrap()
        .write()
        .unwrap();
    std::fs::write(dir.0.join("in.3mf"), &bytes).unwrap();
    for (angle, file, expected) in [
        (10.0, "ten.3mf", 50.0),
        (
            25.0,
            "twenty-five.3mf",
            150.0 + 20.0 / 20_f64.to_radians().cos(),
        ),
    ] {
        let result = apply(
            &dir,
            "in.3mf",
            file,
            json!([{"mode":"smart","color":2,"seed":[2,2,0],"normal":[0,0,1],"maxEdgeAngleDeg":angle}]),
            json!([]),
        );
        assert!(
            (area(&result, 2) - expected).abs() < 1e-4,
            "{angle}: {} vs {expected}",
            area(&result, 2)
        );
    }
    assert_eq!(std::fs::read(dir.0.join("in.3mf")).unwrap(), bytes);
}

#[test]
fn smart_ninety_degrees_crosses_right_angled_half_mm_steps() {
    let dir = TestDir::new("paint-right-angled-steps");
    let points = [
        (0.0, 0.0),
        (5.0, 0.0),
        (5.0, 0.5),
        (10.0, 0.5),
        (10.0, 1.0),
        (15.0, 1.0),
    ];
    let mesh = splitter_mesh::Mesh {
        positions: points
            .iter()
            .flat_map(|&(x, z)| [[x, 0.0, z], [x, 10.0, z]])
            .collect(),
        triangles: (0..5)
            .flat_map(|i| {
                let a = 2 * i;
                [[a, a + 2, a + 3], [a, a + 3, a + 1]]
            })
            .collect(),
        tri_attr: vec![1; 10],
    };
    std::fs::write(
        dir.0.join("in.3mf"),
        Document::from_meshes(&[("Steps", &mesh)])
            .unwrap()
            .write()
            .unwrap(),
    )
    .unwrap();
    for (angle, file, expected) in [(60.0, "sixty.3mf", 50.0), (90.0, "ninety.3mf", 160.0)] {
        let result = apply(
            &dir,
            "in.3mf",
            file,
            json!([{"mode":"smart","color":2,"seed":[2,2,0],"normal":[0,0,1],"maxEdgeAngleDeg":angle}]),
            json!([]),
        );
        assert!((area(&result, 2) - expected).abs() < 1e-4);
    }
}
