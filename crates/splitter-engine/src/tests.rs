use super::*;
use splitter_protocol::{CutPlaneResult, GeometryInfo, MAX_PLANES, OP_PLANE_CUT};
use std::io::Cursor;

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Input that holds back end of input until the engine has answered a given
/// request; end of input cancels running jobs, so tests of jobs need it.
struct GatedInput {
    inner: Cursor<Vec<u8>>,
    out: Shared,
    until_final_of: Option<u64>,
}

impl GatedInput {
    fn answered(&self, id: u64) -> bool {
        let bytes = self.out.0.lock().unwrap().clone();
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|l| serde_json::from_str::<Message>(l).ok())
            .any(|m| m.id() == Some(id) && !matches!(m, Message::Progress { .. }))
    }
}

impl std::io::Read for GatedInput {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let data = self.fill_buf()?;
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for GatedInput {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.inner.position() as usize >= self.inner.get_ref().len() {
            if let Some(id) = self.until_final_of {
                let deadline = Instant::now() + Duration::from_secs(10);
                while !self.answered(id) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        self.inner.fill_buf()
    }
    fn consume(&mut self, amount: usize) {
        self.inner.consume(amount);
    }
}

fn run(input: &str, config: Config) -> (i32, Vec<Message>) {
    run_until(input, config, None)
}

fn run_until(input: &str, config: Config, until_final_of: Option<u64>) -> (i32, Vec<Message>) {
    let out = Shared::default();
    let gated = GatedInput {
        inner: Cursor::new(input.as_bytes().to_vec()),
        out: out.clone(),
        until_final_of,
    };
    let code = serve(gated, out.clone(), config);
    let bytes = out.0.lock().unwrap().clone();
    let messages = String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}")))
        .collect();
    (code, messages)
}

const HELLO: &str = r#"{"id":1,"cmd":"hello","args":{"protocol":{"min":1,"max":1},"client":"test","clientVersion":"0"}}"#;

fn error_code(message: &Message) -> ErrorKind {
    match message {
        Message::Error { error, .. } => error.code,
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn hello_agrees_on_a_version_and_reports_limits() {
    let (code, messages) = run(
        &format!("{HELLO}\n"),
        Config {
            max_file_bytes: 77,
            debug: false,
        },
    );
    assert_eq!(code, 0, "end of input ends the session cleanly");
    let Message::Result { id: 1, data } = &messages[0] else {
        panic!("{messages:?}")
    };
    let hello: HelloResult = serde_json::from_value(data.clone()).unwrap();
    assert_eq!(hello.protocol, 1);
    assert_eq!(hello.engine, ENGINE_NAME);
    assert_eq!(hello.version, VERSION);
    assert_eq!(
        hello.limits,
        Limits {
            max_line_bytes: MAX_LINE_BYTES as u64,
            max_file_bytes: 77
        }
    );
}

#[test]
fn commands_before_hello_are_refused() {
    let (_, messages) = run("{\"id\":5,\"cmd\":\"ping\"}\n", Config::default());
    assert_eq!(messages[0].id(), Some(5));
    assert_eq!(error_code(&messages[0]), ErrorKind::NotReady);
}

#[test]
fn a_hello_without_a_common_version_names_the_engine_range() {
    let input = r#"{"id":1,"cmd":"hello","args":{"protocol":{"min":7,"max":9},"client":"test","clientVersion":"0"}}"#;
    let (_, messages) = run(
        &format!("{input}\n{{\"id\":2,\"cmd\":\"ping\"}}\n"),
        Config::default(),
    );
    let Message::Error { error, .. } = &messages[0] else {
        panic!()
    };
    assert_eq!(error.code, ErrorKind::ProtocolUnsupported);
    assert_eq!(error.params.get("min").map(String::as_str), Some("1"));
    assert_eq!(
        error_code(&messages[1]),
        ErrorKind::NotReady,
        "a failed hello does not open the session"
    );
}

#[test]
fn version_capabilities_ping_and_shutdown() {
    let input = format!("{HELLO}\n{{\"id\":2,\"cmd\":\"version\"}}\n{{\"id\":3,\"cmd\":\"capabilities\"}}\n{{\"id\":4,\"cmd\":\"ping\",\"args\":{{\"n\":9}}}}\n{{\"id\":5,\"cmd\":\"shutdown\"}}\n{{\"id\":6,\"cmd\":\"ping\"}}\n");
    let (code, messages) = run(&input, Config::default());
    assert_eq!(code, 0);
    assert_eq!(
        messages.len(),
        5,
        "nothing is read after shutdown: {messages:?}"
    );
    let Message::Result { data, .. } = &messages[1] else {
        panic!()
    };
    assert_eq!(data["version"], VERSION);
    let Message::Result { data, .. } = &messages[2] else {
        panic!()
    };
    let caps: Capabilities = serde_json::from_value(data.clone()).unwrap();
    assert!(caps.commands.contains(&"checksum".to_string()));
    assert!(
        !caps.commands.iter().any(|c| c.starts_with("debug.")),
        "debug commands stay hidden"
    );
    assert_eq!(
        caps.geometry.as_ref().map(|g| g.name.as_str()),
        Some(geometry::kernel::NAME)
    );
    assert!(caps.commands.contains(&"cut_plane".to_string()));
    let Message::Result { data, .. } = &messages[3] else {
        panic!()
    };
    assert_eq!(data, &json!({"pong": true, "echo": {"n": 9}}));
    assert!(matches!(messages[4], Message::Result { id: 5, .. }));
}

#[test]
fn broken_lines_get_an_error_and_the_session_goes_on() {
    let long = format!(
        "{{\"id\":2,\"cmd\":\"ping\",\"args\":\"{}\"}}",
        "x".repeat(MAX_LINE_BYTES)
    );
    let input = format!("{HELLO}\nnot json\n{{\"id\":3}}\n{long}\n{{\"id\":4,\"cmd\":\"nope\"}}\n\n{{\"id\":5,\"cmd\":\"ping\"}}\n");
    let (_, messages) = run(&input, Config::default());
    assert_eq!(messages[1].id(), None);
    assert_eq!(error_code(&messages[1]), ErrorKind::BadRequest);
    assert_eq!(
        messages[2].id(),
        Some(3),
        "the id is kept when only the shape is wrong"
    );
    assert_eq!(error_code(&messages[2]), ErrorKind::BadRequest);
    assert_eq!(error_code(&messages[3]), ErrorKind::LineTooLong);
    assert_eq!(error_code(&messages[4]), ErrorKind::UnknownCommand);
    assert!(
        matches!(messages[5], Message::Result { id: 5, .. }),
        "blank lines are skipped"
    );
}

#[test]
fn debug_commands_are_unknown_unless_enabled() {
    let (_, messages) = run(
        &format!("{HELLO}\n{{\"id\":2,\"cmd\":\"debug.crash\"}}\n"),
        Config::default(),
    );
    assert_eq!(error_code(&messages[1]), ErrorKind::UnknownCommand);
}

#[test]
fn checksum_reads_by_path_with_progress() {
    let dir = std::env::temp_dir().join(format!("splitter-engine-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("model.bin");
    std::fs::write(&file, b"abc").unwrap();
    let path = serde_json::to_string(file.to_str().unwrap()).unwrap();
    let input =
        format!("{HELLO}\n{{\"id\":2,\"cmd\":\"checksum\",\"args\":{{\"path\":{path}}}}}\n");
    let (_, messages) = run_until(&input, Config::default(), Some(2));
    assert!(messages
        .iter()
        .any(|m| matches!(m, Message::Progress { id: 2, .. })));
    let Message::Result { id: 2, data } = messages.last().unwrap() else {
        panic!("{messages:?}")
    };
    assert_eq!(data["size"], 3);
    assert_eq!(
        data["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let (_, messages) = run_until(
        &input,
        Config {
            max_file_bytes: 2,
            debug: false,
        },
        Some(2),
    );
    assert_eq!(
        error_code(messages.last().unwrap()),
        ErrorKind::FileTooLarge
    );

    let missing = serde_json::to_string(dir.join("missing.3mf").to_str().unwrap()).unwrap();
    let dir_arg = serde_json::to_string(dir.to_str().unwrap()).unwrap();
    for (arg, expected) in [
        (missing, ErrorKind::FileNotFound),
        (dir_arg, ErrorKind::NotAFile),
        ("\"relative.3mf\"".into(), ErrorKind::PathNotAbsolute),
    ] {
        let input =
            format!("{HELLO}\n{{\"id\":2,\"cmd\":\"checksum\",\"args\":{{\"path\":{arg}}}}}\n");
        let (_, messages) = run_until(&input, Config::default(), Some(2));
        let last = messages.last().unwrap();
        assert_eq!(error_code(last), expected);
        let text = serde_json::to_string(last).unwrap();
        assert!(
            !text.contains("missing.3mf") && !text.contains("relative.3mf"),
            "no path in errors: {text}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn end_of_input_cancels_a_running_job() {
    let config = Config {
        debug: true,
        ..Config::default()
    };
    let started = Instant::now();
    let (code, messages) = run(
        &format!("{HELLO}\n{{\"id\":2,\"cmd\":\"debug.wait\",\"args\":{{\"ms\":60000}}}}\n"),
        config,
    );
    assert_eq!(code, 0);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(error_code(messages.last().unwrap()), ErrorKind::Cancelled);
}

// ---- cut_plane -------------------------------------------------------------

/// Closed, outward-oriented 10 mm cube with its corner at the origin, split into
/// many small triangles along Z so a centroid sort gives two clean halves.
fn layered_box(layers: usize) -> geometry::Mesh {
    let mut mesh = geometry::Mesh::default();
    let tri = |a: [f64; 3], b: [f64; 3], c: [f64; 3], mesh: &mut geometry::Mesh| {
        let base = mesh.positions.len() as u32;
        mesh.positions.extend([a, b, c]);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.tri_attr.push(0);
    };
    let s = 10.0;
    let h = s / layers as f64;
    tri([0.0, 0.0, 0.0], [s, s, 0.0], [s, 0.0, 0.0], &mut mesh);
    tri([0.0, 0.0, 0.0], [0.0, s, 0.0], [s, s, 0.0], &mut mesh);
    tri([0.0, 0.0, s], [s, 0.0, s], [s, s, s], &mut mesh);
    tri([0.0, 0.0, s], [s, s, s], [0.0, s, s], &mut mesh);
    for k in 0..layers {
        let (z0, z1) = (k as f64 * h, (k + 1) as f64 * h);
        let quads = [
            ([0.0, 0.0], [s, 0.0]),
            ([s, 0.0], [s, s]),
            ([s, s], [0.0, s]),
            ([0.0, s], [0.0, 0.0]),
        ];
        for (p, q) in quads {
            tri(
                [p[0], p[1], z0],
                [q[0], q[1], z0],
                [q[0], q[1], z1],
                &mut mesh,
            );
            tri(
                [p[0], p[1], z0],
                [q[0], q[1], z1],
                [p[0], p[1], z1],
                &mut mesh,
            );
        }
    }
    mesh
}

struct TestDir(std::path::PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("splitter-cut-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        Self(dir)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_stl(path: &std::path::Path, mesh: &geometry::Mesh) {
    mesh_io::write_binary_stl(std::fs::File::create(path).unwrap(), mesh).unwrap();
}

fn cut_request(
    input: &std::path::Path,
    out: &std::path::Path,
    planes: serde_json::Value,
) -> String {
    let args = json!({"input": input.to_str().unwrap(), "outputDir": out.to_str().unwrap(), "planes": planes});
    format!(
        "{HELLO}\n{}",
        encode_line(&Request {
            id: 2,
            cmd: "cut_plane".into(),
            args
        })
    )
}

#[test]
fn stl_round_trip_welds_and_measures() {
    let dir = TestDir::new("io");
    let file = dir.0.join("box.stl");
    write_stl(&file, &layered_box(4));
    let size = std::fs::metadata(&file).unwrap().len();
    let mesh = mesh_io::read_stl(std::fs::File::open(&file).unwrap(), size, &|| false).unwrap();
    assert_eq!(mesh.triangles.len(), 4 + 4 * 4 * 2);
    // 4 corners per ring, 5 rings: welded, not three per triangle.
    assert_eq!(mesh.positions.len(), 20);
    let m = mesh_io::measure(&mesh);
    assert!((m.volume - 1000.0).abs() < 1e-3, "volume {}", m.volume);
    assert!(m.watertight);
    assert_eq!(m.bbox_min, [0.0, 0.0, 0.0]);
    assert_eq!(m.bbox_max, [10.0, 10.0, 10.0]);

    let ascii = b"solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
    let mesh = mesh_io::read_stl(&ascii[..], ascii.len() as u64, &|| false).unwrap();
    assert_eq!((mesh.triangles.len(), mesh.positions.len()), (1, 3));
    assert!(!mesh_io::measure(&mesh).watertight);

    assert_eq!(
        mesh_io::read_stl(&b"garbage"[..], 7, &|| false),
        Err(mesh_io::ReadError::Malformed("not a stl"))
    );
    let mut huge = [0u8; 84];
    huge[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    let claimed = 84 + u32::MAX as u64 * 50;
    assert_eq!(
        mesh_io::read_stl(&huge[..], claimed, &|| false),
        Err(mesh_io::ReadError::TooManyTriangles(u32::MAX as u64))
    );
}

#[test]
fn cut_plane_writes_parts_with_sides_and_progress() {
    let dir = TestDir::new("ok");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(10));
    let out = dir.0.join("out");
    let request = cut_request(
        &input,
        &out,
        json!([{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 2.0]}]),
    );
    let (_, messages) = run_until(&request, Config::default(), Some(2));
    let stages: std::collections::BTreeSet<String> = messages
        .iter()
        .filter_map(|m| match m {
            Message::Progress { progress, .. } => Some(progress.stage.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        stages,
        ["cut", "read", "write"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    );
    let Message::Result { id: 2, data } = messages.last().unwrap() else {
        panic!("{messages:?}")
    };
    let result: CutPlaneResult = serde_json::from_value(data.clone()).unwrap();
    assert!(result.exact && result.capped);
    assert_eq!(result.parts.len(), 2);
    assert_eq!(result.parts[0].sides, vec![1]);
    assert_eq!(result.parts[1].sides, vec![-1]);
    assert!(result.parts[0].bbox_min[2] >= 5.0 - 1e-9);
    assert!(result.parts[1].bbox_max[2] <= 5.0 + 1e-9);
    // Real cut: both halves closed, half the volume each.
    for part in &result.parts {
        assert!(part.watertight, "{part:?}");
        assert!((part.volume_mm3 - 500.0).abs() < 1e-6, "{part:?}");
        assert!(
            !part.file.contains('/') && !part.file.contains('\\'),
            "a file name, not a path"
        );
        let written = std::fs::metadata(out.join(&part.file)).unwrap().len();
        assert_eq!(written, 84 + part.triangles * 50);
    }
}

#[test]
fn cut_plane_with_two_planes_gives_four_quarters() {
    let dir = TestDir::new("two");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(10));
    let planes = json!([
        {"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]},
        {"origin": [5.0, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}
    ]);
    let (_, messages) = run_until(
        &cut_request(&input, &dir.0.join("out"), planes),
        Config::default(),
        Some(2),
    );
    let Message::Result { data, .. } = messages.last().unwrap() else {
        panic!("{messages:?}")
    };
    let result: CutPlaneResult = serde_json::from_value(data.clone()).unwrap();
    let sides: Vec<Vec<i8>> = result.parts.iter().map(|p| p.sides.clone()).collect();
    assert_eq!(
        sides,
        vec![vec![1, 1], vec![1, -1], vec![-1, 1], vec![-1, -1]]
    );
    let volume: f64 = result.parts.iter().map(|p| p.volume_mm3).sum();
    assert!((volume - 1000.0).abs() < 1e-6, "volume is kept: {volume}");
    assert!(result
        .parts
        .iter()
        .all(|p| p.watertight && (p.volume_mm3 - 250.0).abs() < 1e-6));
}

#[test]
fn cut_plane_refuses_bad_requests_without_writing() {
    let dir = TestDir::new("bad");
    let input = dir.0.join("box.stl");
    write_stl(&input, &layered_box(4));
    let out = dir.0.join("out");
    let plane = json!([{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]}]);
    let many: Vec<_> = (0..=MAX_PLANES)
        .map(|i| json!({"origin": [0.0, 0.0, i as f64], "normal": [0.0, 0.0, 1.0]}))
        .collect();
    let cases: Vec<(String, ErrorKind)> = vec![
        (
            cut_request(&input, &out, json!([])),
            ErrorKind::TooManyPlanes,
        ),
        (
            cut_request(&input, &out, json!(many)),
            ErrorKind::TooManyPlanes,
        ),
        (
            cut_request(
                &input,
                &out,
                json!([{"origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 0.0]}]),
            ),
            ErrorKind::InvalidPlane,
        ),
        (
            cut_request(
                &input,
                &out,
                json!([{"origin": [0.0, 0.0, 50.0], "normal": [0.0, 0.0, 1.0]}]),
            ),
            ErrorKind::NothingToCut,
        ),
        (
            cut_request(&input, &dir.0.join("missing"), plane.clone()),
            ErrorKind::OutputUnusable,
        ),
        (
            cut_request(&input, &input, plane.clone()),
            ErrorKind::OutputUnusable,
        ),
        (
            cut_request(&dir.0.join("missing.stl"), &out, plane.clone()),
            ErrorKind::FileNotFound,
        ),
        (
            cut_request(std::path::Path::new("relative.stl"), &out, plane.clone()),
            ErrorKind::PathNotAbsolute,
        ),
    ];
    for (request, expected) in cases {
        let (_, messages) = run_until(&request, Config::default(), Some(2));
        let last = messages.last().unwrap();
        assert_eq!(error_code(last), expected, "{request}");
        let text = serde_json::to_string(last).unwrap();
        assert!(
            !text.contains(dir.0.to_str().unwrap()),
            "no path in errors: {text}"
        );
        assert_eq!(
            std::fs::read_dir(&out).unwrap().count(),
            0,
            "nothing written for {expected:?}"
        );
    }
    // An output folder that already holds a file is refused: the engine only adds.
    std::fs::write(out.join("keep.txt"), b"x").unwrap();
    let (_, messages) = run_until(
        &cut_request(&input, &out, plane),
        Config::default(),
        Some(2),
    );
    assert_eq!(
        error_code(messages.last().unwrap()),
        ErrorKind::OutputUnusable
    );
    assert_eq!(std::fs::read(out.join("keep.txt")).unwrap(), b"x");
    // Not a STL at all.
    let junk = dir.0.join("junk.stl");
    std::fs::write(&junk, b"definitely not a mesh").unwrap();
    std::fs::remove_file(out.join("keep.txt")).unwrap();
    let (_, messages) = run_until(
        &cut_request(
            &junk,
            &out,
            json!([{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]}]),
        ),
        Config::default(),
        Some(2),
    );
    assert_eq!(
        error_code(messages.last().unwrap()),
        ErrorKind::MeshUnreadable
    );
}

#[test]
fn a_cut_can_be_cancelled() {
    let dir = TestDir::new("cancel");
    let input = dir.0.join("big.stl");
    write_stl(&input, &layered_box(20_000));
    let request = cut_request(
        &input,
        &dir.0.join("out"),
        json!([{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]}]),
    );
    let request = format!("{request}{{\"id\":3,\"cmd\":\"cancel\",\"args\":{{\"target\":2}}}}\n");
    let (_, messages) = run_until(&request, Config::default(), Some(2));
    let last = messages
        .iter()
        .rev()
        .find(|m| m.id() == Some(2) && !matches!(m, Message::Progress { .. }))
        .unwrap();
    // Either the cancel arrived in time, or the job was already done; never a crash or a hang.
    assert!(
        matches!(last, Message::Result { .. }) || error_code(last) == ErrorKind::Cancelled,
        "{last:?}"
    );
}

/// A backend that offers nothing answers `unsupported` through the default method.
#[test]
fn a_backend_without_the_operation_is_unsupported() {
    struct Empty;
    impl geometry::Backend for Empty {
        fn info(&self) -> GeometryInfo {
            GeometryInfo {
                name: "empty".into(),
                version: "0".into(),
                operations: vec![],
            }
        }
    }
    struct NoJob;
    impl geometry::Job for NoJob {
        fn cancelled(&self) -> bool {
            false
        }
        fn progress(&mut self, _: u64, _: Option<u64>) {}
    }
    let backend: &dyn geometry::Backend = &Empty;
    assert!(!backend.offers(OP_PLANE_CUT));
    let options = geometry::CutOptions {
        cap: true,
        separate_pieces: false,
    };
    assert_eq!(
        backend.cut_plane(&layered_box(1), &[], options, &mut NoJob),
        Err(geometry::GeometryError::Unsupported)
    );
}

/// The stand-in still drives the protocol layer: whole triangles by centroid, no caps.
#[test]
fn the_stub_sorts_whole_triangles_and_says_so() {
    struct NoJob;
    impl geometry::Job for NoJob {
        fn cancelled(&self) -> bool {
            false
        }
        fn progress(&mut self, _: u64, _: Option<u64>) {}
    }
    use geometry::Backend;
    let mesh = layered_box(10);
    let plane = splitter_protocol::CutPlane {
        origin: [0.0, 0.0, 5.0],
        normal: [0.0, 0.0, 1.0],
        region: None,
    };
    let options = geometry::CutOptions {
        cap: true,
        separate_pieces: false,
    };
    let outcome = geometry::stub::StubBackend
        .cut_plane(&mesh, &[plane], options, &mut NoJob)
        .unwrap();
    assert!(!outcome.exact && !outcome.capped);
    let triangles: usize = outcome.pieces.iter().map(|p| p.mesh.triangles.len()).sum();
    assert_eq!(triangles, mesh.triangles.len());
}

#[path = "project_tests.rs"]
mod project_pipeline;

#[path = "color_tests.rs"]
mod color_tests;
#[path = "fit_connector_tests.rs"]
mod fit_connector_tests;
#[path = "fit_tests.rs"]
mod fit_tests;
#[path = "modifier_tests.rs"]
mod modifier_tests;
#[path = "objects_tests.rs"]
mod objects_tests;
#[path = "ops_tests.rs"]
mod ops_tests;
#[path = "paint_apply_tests.rs"]
mod paint_apply_tests;
#[path = "region_tests.rs"]
mod region_tests;
#[path = "matrix_tests.rs"]
mod matrix_tests;
