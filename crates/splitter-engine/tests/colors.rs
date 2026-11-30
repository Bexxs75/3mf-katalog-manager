//! Exercise the shipped sidecar through the same client as the catalog.
use serde_json::{json, Value};
use splitter_protocol::client::{ClientOptions, EngineClient, RequestOptions};
use std::{path::Path, time::Duration};

#[test]
fn color_commands_over_real_sidecar() {
    let dir = std::env::temp_dir().join(format!("splitter-colors-client-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let mesh = splitter_testkit::painted::hemispheres(2);
    let mut doc = splitter_3mf::Document::from_meshes(&[("Painted", &mesh)]).unwrap();
    let root = doc.root_model_path().to_owned();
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
    for o in doc.model_mut(&root).unwrap().objects_mut() {
        o.mesh_mut()
            .unwrap()
            .tri_columns
            .push(splitter_3mf::model::TriColumn::from_values(
                "paint_color",
                codes.iter().map(|s| Some(s.as_str())),
            ));
    }
    std::fs::write(dir.join("in.3mf"), doc.write().unwrap()).unwrap();
    let mut client = EngineClient::spawn(
        Path::new(env!("CARGO_BIN_EXE_mf-splitter-engine")),
        &ClientOptions::new("colors-test", "0"),
    )
    .unwrap();
    let request = || RequestOptions::timeout(Duration::from_secs(20));
    let caps = client
        .request("capabilities", Value::Null, request())
        .unwrap();
    for name in [
        "analyze_colors",
        "color_split",
        "smooth_paint",
        "paint_apply",
    ] {
        assert!(caps["commands"].as_array().unwrap().contains(&json!(name)));
    }
    let analysis = client
        .request(
            "analyze_colors",
            json!({"input":dir.join("in.3mf")}),
            request(),
        )
        .unwrap();
    assert_eq!(analysis["objects"][0]["islandCount"], 2);
    let result = client
        .request(
            "color_split",
            json!({"input":dir.join("in.3mf"),"outputDir":dir.join("out")}),
            request(),
        )
        .unwrap();
    assert_eq!(result["parts"].as_array().unwrap().len(), 2);
    for part in result["parts"].as_array().unwrap() {
        splitter_3mf::Document::read(
            &std::fs::read(dir.join("out").join(part["file"].as_str().unwrap())).unwrap(),
        )
        .unwrap();
    }
    client
        .request(
            "smooth_paint",
            json!({"input":dir.join("in.3mf"),"output":dir.join("smooth.3mf")}),
            request(),
        )
        .unwrap();
    splitter_3mf::Document::read(&std::fs::read(dir.join("smooth.3mf")).unwrap()).unwrap();
    client.shutdown(Duration::from_secs(5)).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
