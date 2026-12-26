//! The real engine program driven by the client the catalog uses.

use serde_json::{json, Value};
use splitter_protocol::client::{ClientError, ClientOptions, EngineClient, RequestOptions};
use splitter_protocol::{cmd, ErrorKind, Progress};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ENGINE: &str = env!("CARGO_BIN_EXE_mf-splitter-engine");

fn options(debug: bool) -> ClientOptions {
    let mut options = ClientOptions::new("tests", "0.0.0");
    if debug {
        options
            .env
            .push((splitter_protocol::DEBUG_ENV.into(), "1".into()));
    }
    options
}

fn spawn(debug: bool) -> EngineClient {
    EngineClient::spawn(Path::new(ENGINE), &options(debug)).expect("engine starts")
}

fn alive(pid: u32) -> bool {
    // Only meaningful on Linux; elsewhere the tests rely on `kill` having waited.
    if cfg!(target_os = "linux") {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|stat| !stat.contains(") Z "))
    } else {
        false
    }
}

#[test]
fn handshake_version_capabilities_ping_shutdown() {
    let mut client = spawn(false);
    assert_eq!(client.hello().protocol, 2);
    assert_eq!(client.hello().version, env!("CARGO_PKG_VERSION"));
    let version = client
        .request(
            cmd::VERSION,
            Value::Null,
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap();
    assert_eq!(version["engine"], "mf-splitter-engine");
    let caps = client
        .request(
            cmd::CAPABILITIES,
            Value::Null,
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap();
    assert_eq!(caps["formats"], json!(["stl", "3mf"]));
    assert!(caps["commands"]
        .as_array()
        .unwrap()
        .contains(&json!("ping")));
    let pong = client
        .request(
            cmd::PING,
            json!({"n": 1}),
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap();
    assert_eq!(pong["pong"], true);
    let pid = client.pid();
    client.shutdown(Duration::from_secs(5)).unwrap();
    assert!(!alive(pid));
}

#[test]
fn checksum_streams_progress() {
    let dir = std::env::temp_dir().join(format!("splitter-client-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("big.bin");
    std::fs::write(&file, vec![7u8; 3 * 1024 * 1024]).unwrap();
    let mut client = spawn(false);
    let mut seen: Vec<Progress> = Vec::new();
    let mut on_progress = |p: &Progress| seen.push(p.clone());
    let result = client
        .request(
            cmd::CHECKSUM,
            json!({"path": file}),
            RequestOptions {
                timeout: Duration::from_secs(20),
                cancel: None,
                on_progress: Some(&mut on_progress),
            },
        )
        .unwrap();
    assert_eq!(result["size"], 3 * 1024 * 1024);
    assert!(!seen.is_empty());
    assert_eq!(seen.last().unwrap().done, 3 * 1024 * 1024);
    assert!(seen
        .iter()
        .all(|p| p.stage == "read" && p.total == Some(3 * 1024 * 1024)));
    let error = client
        .request(
            cmd::CHECKSUM,
            json!({"path": dir.join("nope.3mf")}),
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap_err();
    assert!(
        matches!(error, ClientError::Engine(ref e) if e.code == ErrorKind::FileNotFound),
        "{error:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cancel_is_confirmed_by_the_engine() {
    let mut client = spawn(true);
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let error = client
        .request(
            cmd::DEBUG_WAIT,
            json!({"ms": 60_000}),
            RequestOptions {
                timeout: Duration::from_secs(30),
                cancel: Some(&cancel),
                on_progress: None,
            },
        )
        .unwrap_err();
    assert!(matches!(error, ClientError::Cancelled), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    // The engine survived the cancel and takes the next request.
    let pong = client
        .request(
            cmd::PING,
            Value::Null,
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap();
    assert_eq!(pong["pong"], true);
}

#[test]
fn a_timeout_kills_the_engine() {
    let mut client = spawn(true);
    let pid = client.pid();
    let started = Instant::now();
    let error = client
        .request(
            cmd::DEBUG_WAIT,
            json!({"ms": 60_000}),
            RequestOptions::timeout(Duration::from_millis(300)),
        )
        .unwrap_err();
    assert!(matches!(error, ClientError::Timeout), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!alive(pid), "the process is gone after a timeout");
}

#[test]
fn a_crash_is_an_error_value_not_a_crash_of_the_caller() {
    let mut client = spawn(true);
    let error = client
        .request(
            cmd::DEBUG_CRASH,
            Value::Null,
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap_err();
    assert!(
        matches!(
            error,
            ClientError::Crashed {
                exit_code: Some(101),
                signal: None
            }
        ),
        "{error:?}"
    );
    assert!(!error.out_of_memory(&client.stderr_tail()));
    // Further requests on the dead engine fail cleanly as well.
    let error = client
        .request(
            cmd::PING,
            Value::Null,
            RequestOptions::timeout(Duration::from_secs(2)),
        )
        .unwrap_err();
    assert!(matches!(error, ClientError::Crashed { .. }), "{error:?}");
}

/// The kernel's out-of-memory killer ends a process with SIGKILL; the client names the signal and
/// counts it as lack of memory.
#[cfg(unix)]
#[test]
fn an_engine_killed_by_the_kernel_counts_as_out_of_memory() {
    let mut client = spawn(true);
    let pid = client.pid();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        let _ = Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status();
    });
    let error = client
        .request(
            cmd::DEBUG_WAIT,
            json!({"ms": 60_000}),
            RequestOptions::timeout(Duration::from_secs(20)),
        )
        .unwrap_err();
    assert!(
        matches!(
            error,
            ClientError::Crashed {
                exit_code: None,
                signal: Some(9)
            }
        ),
        "{error:?}"
    );
    assert!(error.out_of_memory(&client.stderr_tail()));
}

#[test]
fn garbage_output_is_a_protocol_error_and_kills_the_engine() {
    let mut client = spawn(true);
    let pid = client.pid();
    let error = client
        .request(
            cmd::DEBUG_GARBAGE,
            Value::Null,
            RequestOptions::timeout(Duration::from_secs(5)),
        )
        .unwrap_err();
    assert!(matches!(error, ClientError::Protocol(_)), "{error:?}");
    assert!(!alive(pid));
}

#[test]
fn one_job_at_a_time() {
    // The client sends one request at a time, so talk raw protocol to send two.
    let mut child = Command::new(ENGINE)
        .env(splitter_protocol::DEBUG_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    writeln!(stdin, r#"{{"id":1,"cmd":"hello","args":{{"protocol":{{"min":1,"max":1}},"client":"t","clientVersion":"0"}}}}"#).unwrap();
    writeln!(
        stdin,
        r#"{{"id":2,"cmd":"debug.wait","args":{{"ms":60000}}}}"#
    )
    .unwrap();
    writeln!(stdin, r#"{{"id":3,"cmd":"debug.wait","args":{{"ms":10}}}}"#).unwrap();
    let mut busy = false;
    let mut line = String::new();
    for _ in 0..200 {
        line.clear();
        stdout.read_line(&mut line).unwrap();
        if line.contains("\"id\":3") {
            busy = line.contains("\"busy\"");
            break;
        }
    }
    assert!(busy, "second job refused: {line}");
    // Closing stdin ends the session, the running job included.
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}

#[test]
fn an_incompatible_engine_is_refused() {
    // A program that answers hello with protocol_unsupported, like a far newer engine would.
    if !cfg!(unix) {
        return;
    }
    let dir = std::env::temp_dir().join(format!("splitter-fake-engine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fake-engine.sh");
    std::fs::write(&fake, "#!/bin/sh\nread line\necho '{\"type\":\"error\",\"id\":1,\"error\":{\"code\":\"protocol_unsupported\",\"messageKey\":\"x\",\"params\":{\"min\":\"5\",\"max\":\"6\"}}}'\nsleep 5\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // A test running beside this one may start a process while the script is still open for writing; that
    // process holds the file for a moment, and Linux then refuses to run it ("text file busy").
    let error = (0..100)
        .find_map(
            |_| match EngineClient::spawn(&fake, &options(false)).err() {
                Some(ClientError::Spawn(std::io::ErrorKind::ExecutableFileBusy)) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    None
                }
                other => Some(other.expect("refused")),
            },
        )
        .expect("the script stayed busy");
    assert!(
        matches!(error, ClientError::Incompatible { engine: Some(r) } if r.min == 5 && r.max == 6),
        "{error:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_missing_program_is_a_spawn_error() {
    let error = EngineClient::spawn(
        Path::new("/nonexistent/mf-splitter-engine"),
        &options(false),
    )
    .err()
    .expect("fails");
    assert!(
        // Windows reports a path below a missing directory as NotADirectory.
        matches!(
            error,
            ClientError::Spawn(std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory)
        ),
        "{error:?}"
    );
}

#[test]
fn a_silent_program_times_out_at_the_handshake() {
    if !cfg!(unix) {
        return;
    }
    let dir = std::env::temp_dir().join(format!("splitter-silent-engine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("silent-engine.sh");
    std::fs::write(&fake, "#!/bin/sh\nexec sleep 30\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut options = options(false);
    options.handshake_timeout = Duration::from_millis(300);
    // Another test may fork while the script's write handle is still open; the
    // child then holds it until its exec and this exec fails with "text file busy".
    let mut error = None;
    let mut started = Instant::now();
    for _ in 0..20 {
        started = Instant::now();
        error = EngineClient::spawn(&fake, &options).err();
        if !matches!(
            error,
            Some(ClientError::Spawn(std::io::ErrorKind::ExecutableFileBusy))
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(error, Some(ClientError::Timeout)), "{error:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the silent process was killed, not waited for"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(feature = "manifold")]
#[test]
fn cut_region_warns_only_for_planes_missing_both_objects() {
    use splitter_testkit::models;
    let dir = std::env::temp_dir().join(format!("splitter-region-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let input = dir.join("boxes.3mf");
    let out = dir.join("out");
    std::fs::create_dir(&out).unwrap();
    let a = models::cube(10.);
    let mut b = a.clone();
    b.translate([40., 0., 0.]);
    let doc = splitter_3mf::Document::from_meshes(&[("a", &a), ("b", &b)]).unwrap();
    std::fs::write(&input, doc.write().unwrap()).unwrap();
    let plane =
        |x: f64| json!({"origin":[x,5,5],"normal":[0,0,1],"region":{"shape":"circle","radius":10}});
    let mut child = Command::new(ENGINE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin,"{}",json!({"id":1,"cmd":"hello","args":{"protocol":{"min":2,"max":2},"client":"t","clientVersion":"0"}})).unwrap();
    writeln!(stdin,"{}",json!({"id":2,"cmd":"cut_plane","args":{"input":input,"outputDir":out,"planes":[plane(5.),plane(100.)]}})).unwrap();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let msg: Value = serde_json::from_str(&line.unwrap()).unwrap();
        assert!(msg.get("error").is_none(), "{msg}");
        if msg["id"] == 2 && msg["type"] == "result" {
            break;
        }
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(std::fs::read_dir(&out).unwrap().count() > 0, "{stderr}");
    std::fs::remove_dir_all(dir).unwrap();
    assert!(!stderr.contains("contains no material"), "{stderr}");
    assert!(!stderr.contains("plane 1 separated nothing"), "{stderr}");
    assert_eq!(
        stderr.matches("plane 2 separated nothing").count(),
        1,
        "{stderr}"
    );
}
