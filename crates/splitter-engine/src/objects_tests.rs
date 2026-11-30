//! Listing the figures of a file and limiting a file to some of them.
use super::*;
use splitter_3mf::Document;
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

fn three_figures(dir: &TestDir) -> std::path::PathBuf {
    let (a, b, c) = (
        models::cube(10.0),
        models::cube(20.0),
        models::icosphere(5.0, 1),
    );
    let doc =
        Document::from_meshes(&[("Würfel", &a), ("Großer Würfel", &b), ("Kugel", &c)]).unwrap();
    let path = dir.0.join("figures.3mf");
    std::fs::write(&path, doc.write().unwrap()).unwrap();
    path
}

#[test]
fn lists_every_figure_with_its_name() {
    let dir = TestDir::new("objects-list");
    let path = three_figures(&dir);
    let listed = call("list_objects", json!({"input": path})).unwrap();
    let objects = listed["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 3);
    let names: Vec<_> = objects
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Würfel", "Großer Würfel", "Kugel"]);
    assert!(objects.iter().all(|o| o["objectId"].as_u64().is_some()));
    // The real triangles of the file, not the simplified ones of the view.
    let triangles: Vec<_> = objects
        .iter()
        .map(|o| o["triangles"].as_u64().unwrap())
        .collect();
    let sphere = models::icosphere(5.0, 1).triangles.len() as u64;
    assert_eq!(triangles, [12, 12, sphere]);
}

#[test]
fn a_mesh_file_is_one_figure() {
    let dir = TestDir::new("objects-stl");
    let path = dir.0.join("cube.stl");
    let mut bytes = Vec::new();
    mesh_io::write_binary_stl(&mut bytes, &project::from_shared(models::cube(10.0))).unwrap();
    std::fs::write(&path, bytes).unwrap();
    let listed = call("list_objects", json!({"input": path})).unwrap();
    assert_eq!(
        listed["objects"],
        json!([{"objectId": 1, "name": null, "plate": null}])
    );
}

#[test]
fn select_writes_only_the_chosen_figures_and_leaves_the_input() {
    let dir = TestDir::new("objects-select");
    let path = three_figures(&dir);
    let original = std::fs::read(&path).unwrap();
    let ids: Vec<u64> = call("list_objects", json!({"input": path})).unwrap()["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["objectId"].as_u64().unwrap())
        .collect();
    let out = dir.0.join("out");
    let done = call(
        "select_objects",
        json!({"input": path, "outputDir": out, "objectIds": [ids[2]]}),
    )
    .unwrap();
    assert_eq!(done, json!({"file": "selected.3mf", "objects": 1}));
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let selected = out.join("selected.3mf");
    let listed = call("list_objects", json!({"input": selected})).unwrap();
    assert_eq!(listed["objects"].as_array().unwrap().len(), 1);
    assert_eq!(listed["objects"][0]["name"], "Kugel");
    assert_eq!(listed["objects"][0]["objectId"].as_u64(), Some(ids[2]));
    // The other operations read the limited file like any project: one figure, one report.
    let check = call("check_mesh", json!({"input": selected})).unwrap();
    assert_eq!(check["objects"].as_array().unwrap().len(), 1);
}

#[test]
fn select_refuses_unknown_figures_mesh_files_and_full_folders() {
    let dir = TestDir::new("objects-refuse");
    let path = three_figures(&dir);
    let out = dir.0.join("out");
    let unknown = call(
        "select_objects",
        json!({"input": path, "outputDir": out, "objectIds": [999]}),
    )
    .unwrap_err();
    assert_eq!(unknown.code, ErrorKind::BadRequest);
    let none = call(
        "select_objects",
        json!({"input": path, "outputDir": out, "objectIds": []}),
    )
    .unwrap_err();
    assert_eq!(none.code, ErrorKind::BadRequest);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    let stl = dir.0.join("cube.stl");
    std::fs::write(&stl, b"solid x\nendsolid x\n").unwrap();
    let mesh = call(
        "select_objects",
        json!({"input": stl, "outputDir": out, "objectIds": [1]}),
    )
    .unwrap_err();
    assert_eq!(mesh.code, ErrorKind::Unsupported);
    std::fs::write(out.join("other.txt"), b"x").unwrap();
    let full = call(
        "select_objects",
        json!({"input": path, "outputDir": out, "objectIds": [1]}),
    )
    .unwrap_err();
    assert_eq!(full.code, ErrorKind::OutputUnusable);
}

#[test]
fn capabilities_offer_the_choice_of_figures() {
    let caps = call("capabilities", Value::Null).unwrap();
    let commands: Vec<_> = caps["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert!(commands.contains(&"list_objects"));
    assert!(commands.contains(&"select_objects"));
}
