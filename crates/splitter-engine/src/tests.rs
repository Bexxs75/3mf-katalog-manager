use super::*;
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
        String::from_utf8_lossy(&bytes).lines().filter_map(|l| serde_json::from_str::<Message>(l).ok()).any(|m| {
            m.id() == Some(id) && !matches!(m, Message::Progress { .. })
        })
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
    let gated = GatedInput { inner: Cursor::new(input.as_bytes().to_vec()), out: out.clone(), until_final_of };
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
    let (code, messages) = run(&format!("{HELLO}\n"), Config { max_file_bytes: 77, debug: false });
    assert_eq!(code, 0, "end of input ends the session cleanly");
    let Message::Result { id: 1, data } = &messages[0] else { panic!("{messages:?}") };
    let hello: HelloResult = serde_json::from_value(data.clone()).unwrap();
    assert_eq!(hello.protocol, 1);
    assert_eq!(hello.engine, ENGINE_NAME);
    assert_eq!(hello.version, VERSION);
    assert_eq!(hello.limits, Limits { max_line_bytes: MAX_LINE_BYTES as u64, max_file_bytes: 77 });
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
    let (_, messages) = run(&format!("{input}\n{{\"id\":2,\"cmd\":\"ping\"}}\n"), Config::default());
    let Message::Error { error, .. } = &messages[0] else { panic!() };
    assert_eq!(error.code, ErrorKind::ProtocolUnsupported);
    assert_eq!(error.params.get("min").map(String::as_str), Some("1"));
    assert_eq!(error_code(&messages[1]), ErrorKind::NotReady, "a failed hello does not open the session");
}

#[test]
fn version_capabilities_ping_and_shutdown() {
    let input = format!("{HELLO}\n{{\"id\":2,\"cmd\":\"version\"}}\n{{\"id\":3,\"cmd\":\"capabilities\"}}\n{{\"id\":4,\"cmd\":\"ping\",\"args\":{{\"n\":9}}}}\n{{\"id\":5,\"cmd\":\"shutdown\"}}\n{{\"id\":6,\"cmd\":\"ping\"}}\n");
    let (code, messages) = run(&input, Config::default());
    assert_eq!(code, 0);
    assert_eq!(messages.len(), 5, "nothing is read after shutdown: {messages:?}");
    let Message::Result { data, .. } = &messages[1] else { panic!() };
    assert_eq!(data["version"], VERSION);
    let Message::Result { data, .. } = &messages[2] else { panic!() };
    let caps: Capabilities = serde_json::from_value(data.clone()).unwrap();
    assert!(caps.commands.contains(&"checksum".to_string()));
    assert!(!caps.commands.iter().any(|c| c.starts_with("debug.")), "debug commands stay hidden");
    assert_eq!(caps.geometry, None);
    let Message::Result { data, .. } = &messages[3] else { panic!() };
    assert_eq!(data, &json!({"pong": true, "echo": {"n": 9}}));
    assert!(matches!(messages[4], Message::Result { id: 5, .. }));
}

#[test]
fn broken_lines_get_an_error_and_the_session_goes_on() {
    let long = format!("{{\"id\":2,\"cmd\":\"ping\",\"args\":\"{}\"}}", "x".repeat(MAX_LINE_BYTES));
    let input = format!("{HELLO}\nnot json\n{{\"id\":3}}\n{long}\n{{\"id\":4,\"cmd\":\"nope\"}}\n\n{{\"id\":5,\"cmd\":\"ping\"}}\n");
    let (_, messages) = run(&input, Config::default());
    assert_eq!(messages[1].id(), None);
    assert_eq!(error_code(&messages[1]), ErrorKind::BadRequest);
    assert_eq!(messages[2].id(), Some(3), "the id is kept when only the shape is wrong");
    assert_eq!(error_code(&messages[2]), ErrorKind::BadRequest);
    assert_eq!(error_code(&messages[3]), ErrorKind::LineTooLong);
    assert_eq!(error_code(&messages[4]), ErrorKind::UnknownCommand);
    assert!(matches!(messages[5], Message::Result { id: 5, .. }), "blank lines are skipped");
}

#[test]
fn debug_commands_are_unknown_unless_enabled() {
    let (_, messages) = run(&format!("{HELLO}\n{{\"id\":2,\"cmd\":\"debug.crash\"}}\n"), Config::default());
    assert_eq!(error_code(&messages[1]), ErrorKind::UnknownCommand);
}

#[test]
fn checksum_reads_by_path_with_progress() {
    let dir = std::env::temp_dir().join(format!("splitter-engine-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("model.bin");
    std::fs::write(&file, b"abc").unwrap();
    let path = serde_json::to_string(file.to_str().unwrap()).unwrap();
    let input = format!("{HELLO}\n{{\"id\":2,\"cmd\":\"checksum\",\"args\":{{\"path\":{path}}}}}\n");
    let (_, messages) = run_until(&input, Config::default(), Some(2));
    assert!(messages.iter().any(|m| matches!(m, Message::Progress { id: 2, .. })));
    let Message::Result { id: 2, data } = messages.last().unwrap() else { panic!("{messages:?}") };
    assert_eq!(data["size"], 3);
    assert_eq!(data["sha256"], "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");

    let (_, messages) = run_until(&input, Config { max_file_bytes: 2, debug: false }, Some(2));
    assert_eq!(error_code(messages.last().unwrap()), ErrorKind::FileTooLarge);

    let missing = serde_json::to_string(dir.join("missing.3mf").to_str().unwrap()).unwrap();
    let dir_arg = serde_json::to_string(dir.to_str().unwrap()).unwrap();
    for (arg, expected) in [(missing, ErrorKind::FileNotFound), (dir_arg, ErrorKind::NotAFile), ("\"relative.3mf\"".into(), ErrorKind::PathNotAbsolute)] {
        let input = format!("{HELLO}\n{{\"id\":2,\"cmd\":\"checksum\",\"args\":{{\"path\":{arg}}}}}\n");
        let (_, messages) = run_until(&input, Config::default(), Some(2));
        let last = messages.last().unwrap();
        assert_eq!(error_code(last), expected);
        let text = serde_json::to_string(last).unwrap();
        assert!(!text.contains("missing.3mf") && !text.contains("relative.3mf"), "no path in errors: {text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn end_of_input_cancels_a_running_job() {
    let config = Config { debug: true, ..Config::default() };
    let started = Instant::now();
    let (code, messages) = run(&format!("{HELLO}\n{{\"id\":2,\"cmd\":\"debug.wait\",\"args\":{{\"ms\":60000}}}}\n"), config);
    assert_eq!(code, 0);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(error_code(messages.last().unwrap()), ErrorKind::Cancelled);
}
