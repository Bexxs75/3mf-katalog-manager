//! Projects whose objects hold more than printable parts: modifiers, support blockers and
//! enforcers (left out and counted) and negative volumes (taken away from the object).
use super::*;
use splitter_3mf::{Document, Entry, Package};
use splitter_mesh::Mesh;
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

/// Axis-aligned box from `lo` to `hi`, outward oriented.
fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let mut mesh = models::cuboid([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]);
    for p in &mut mesh.positions {
        for k in 0..3 {
            p[k] += lo[k];
        }
    }
    mesh
}

fn object_xml(id: u32, mesh: &Mesh) -> String {
    let mut s = format!("  <object id=\"{id}\" type=\"model\">\n   <mesh>\n    <vertices>\n");
    for v in &mesh.positions {
        s += &format!(
            "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
            v[0], v[1], v[2]
        );
    }
    s += "    </vertices>\n    <triangles>\n";
    for t in &mesh.triangles {
        s += &format!(
            "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>\n",
            t[0], t[1], t[2]
        );
    }
    s + "    </triangles>\n   </mesh>\n  </object>\n"
}

/// A Bambu-style project: object 10 is a 20 × 20 × 10 mm box (part 1) with the extra `parts`
/// (id, subtype, mesh) as further components, all in the root model.
fn project(dir: &TestDir, parts: &[(u32, &str, Mesh)]) -> std::path::PathBuf {
    let body = cuboid([0.0, 0.0, 0.0], [20.0, 20.0, 10.0]);
    let mut resources = object_xml(1, &body);
    let mut components = String::from("    <component objectid=\"1\"/>\n");
    let mut settings = String::from(
        "  <object id=\"10\">\n   <metadata key=\"name\" value=\"Rahmen\"/>\n   <metadata key=\"extruder\" value=\"1\"/>\n   <part id=\"1\" subtype=\"normal_part\"><metadata key=\"name\" value=\"Körper\"/></part>\n",
    );
    for (id, subtype, mesh) in parts {
        resources += &object_xml(*id, mesh);
        components += &format!("    <component objectid=\"{id}\"/>\n");
        settings += &format!(
            "   <part id=\"{id}\" subtype=\"{subtype}\"><metadata key=\"name\" value=\"{subtype}\"/></part>\n"
        );
    }
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n <metadata name=\"Application\">BambuStudio-02.00.03.54</metadata>\n <resources>\n{resources}  <object id=\"10\" type=\"model\">\n   <components>\n{components}   </components>\n  </object>\n </resources>\n <build>\n  <item objectid=\"10\" transform=\"1 0 0 0 1 0 0 0 1 100 100 0\"/>\n </build>\n</model>\n"
    );
    let settings = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n{settings}  </object>\n</config>\n"
    );
    let types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/><Default Extension="config" ContentType="text/xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#;
    let bytes = Package::new(vec![
        Entry::new("[Content_Types].xml", types.as_bytes().to_vec()),
        Entry::new("_rels/.rels", rels.as_bytes().to_vec()),
        Entry::new("3D/3dmodel.model", model.into_bytes()),
        Entry::new("Metadata/model_settings.config", settings.into_bytes()),
    ])
    .write()
    .unwrap();
    let path = dir.0.join("project.3mf");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn cut(dir: &TestDir, input: &std::path::Path) -> Result<CutPlaneResult, EngineError> {
    call(
        "cut_plane",
        json!({
            "input": input, "outputDir": dir.0.join("out"),
            "planes": [{"origin": [0.0, 0.0, 3.0], "normal": [0.0, 0.0, 1.0]}],
        }),
    )
    .map(|data| serde_json::from_value(data).unwrap())
}

/// A modifier and a support blocker that reach out of the box, a support enforcer inside it.
fn settings_volumes() -> Vec<(u32, &'static str, Mesh)> {
    vec![
        (
            2,
            "modifier_part",
            cuboid([5.0, 5.0, 5.0], [25.0, 15.0, 15.0]),
        ),
        (
            3,
            "support_blocker",
            cuboid([-5.0, -5.0, -1.0], [5.0, 5.0, 4.0]),
        ),
        (
            4,
            "support_enforcer",
            cuboid([2.0, 2.0, 2.0], [4.0, 4.0, 4.0]),
        ),
    ]
}

#[test]
fn settings_volumes_are_left_out_and_counted() {
    let dir = TestDir::new("modifiers");
    let input = project(&dir, &settings_volumes());
    let listed = call("list_objects", json!({"input": input})).unwrap();
    assert_eq!(listed["objects"][0]["triangles"], 12);
    assert_eq!(listed["objects"][0]["modifierVolumes"], 3);
    assert!(listed["objects"][0].get("negativeVolumes").is_none());
    let result = cut(&dir, &input).unwrap();
    assert_eq!(result.parts.len(), 2);
    // Only the box is printed: the volumes change settings, not the shape.
    let volume: f64 = result.parts.iter().map(|p| p.volume_mm3).sum();
    assert!((volume - 4000.0).abs() < 1e-6, "{volume}");
    let max_x = result
        .parts
        .iter()
        .map(|p| p.bbox_max[0])
        .fold(f64::MIN, f64::max);
    assert!((max_x - 120.0).abs() < 1e-6, "{max_x}");
    // The parts carry no volumes any more, only their printable part.
    let doc =
        Document::read(&std::fs::read(dir.0.join("out").join(&result.parts[0].file)).unwrap())
            .unwrap();
    let settings = String::from_utf8(
        doc.package
            .get("Metadata/model_settings.config")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(settings.contains("normal_part"));
    for subtype in ["modifier_part", "support_blocker", "support_enforcer"] {
        assert!(!settings.contains(subtype), "{subtype}");
    }
}

/// A pocket of 8 × 8 × 5 mm from the top of the box, and a volume that reaches below the plate.
fn pocket() -> Vec<(u32, &'static str, Mesh)> {
    vec![(
        2,
        "negative_part",
        cuboid([6.0, 6.0, 5.0], [14.0, 14.0, 12.0]),
    )]
}

#[cfg(feature = "manifold")]
#[test]
fn negative_volumes_are_taken_away_like_the_slicer_does() {
    let dir = TestDir::new("negative");
    let input = project(&dir, &pocket());
    let listed = call("list_objects", json!({"input": input})).unwrap();
    assert_eq!(listed["objects"][0]["negativeVolumes"], 1);
    assert!(listed["objects"][0].get("modifierVolumes").is_none());
    let result = cut(&dir, &input).unwrap();
    assert_eq!(result.parts.len(), 2);
    let volume: f64 = result.parts.iter().map(|p| p.volume_mm3).sum();
    assert!((volume - (4000.0 - 320.0)).abs() < 1e-3, "{volume}");
    assert!(result.parts.iter().all(|p| p.watertight));
    // The other operations see the same shape.
    let check = call("check_mesh", json!({"input": input})).unwrap();
    assert_eq!(check["objects"].as_array().unwrap().len(), 1);
}

/// Parts of several colours overlap; each one loses only what reaches into it, as in the slicer.
#[cfg(feature = "manifold")]
#[test]
fn overlapping_parts_each_lose_their_share_of_a_negative_volume() {
    let dir = TestDir::new("negative-parts");
    let mut parts = vec![(
        5,
        "normal_part",
        cuboid([10.0, 0.0, 0.0], [30.0, 20.0, 10.0]),
    )];
    parts.extend(pocket());
    let input = project(&dir, &parts);
    let source = crate::ops_mesh::Input::read(
        input.to_str().unwrap(),
        u64::MAX,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    let mesh = source.mesh(&source.objects[0]).unwrap();
    // Body 4000 - 8·8·5, second part 4000 - 4·8·5 (the overlap counts in both shells).
    let volume = mesh.signed_volume();
    assert!((volume - (3680.0 + 3840.0)).abs() < 1e-3, "{volume}");
    assert_eq!(splitter_mesh::split_components(&mesh).len(), 2);
}

#[cfg(not(feature = "manifold"))]
#[test]
fn negative_volumes_without_booleans_name_their_reason() {
    let dir = TestDir::new("negative-stub");
    let input = project(&dir, &pocket());
    let error = cut(&dir, &input).unwrap_err();
    assert_eq!(error.code, ErrorKind::GeometryFailed);
    assert_eq!(error.detail.as_deref(), Some("negative_volume_failed"));
    assert!(
        !dir.0.join("out").exists() || std::fs::read_dir(dir.0.join("out")).unwrap().count() == 0
    );
}
