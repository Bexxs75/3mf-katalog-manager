use super::*;
use serde_json::json;
use std::collections::VecDeque;

fn app() -> (Arc<App>, Session) {
    let config = Config::from_lookup(|key| match key {
        "KATALOG_DB" => Some("/unused-ui-crash/catalog.db".into()),
        "KATALOG_ROOTS" => Some("/unused-ui-crash".into()),
        "KATALOG_ALLOWED_HOSTS" => Some("localhost:8080".into()),
        _ => None,
    })
    .unwrap();
    let mut data = Data {
        auth: Some(AuthFile { version: 1, password_hash: "unused".into(), must_change: false, updated_at: 100 }),
        sessions: HashMap::new(),
        limits: Limits::default(),
        revision: 0,
    };
    let session = new_session(&mut data, "test", 100).unwrap();
    let app = Arc::new(App {
        restore: restore_upload::Runtime::default(),
        events: Arc::default(),
        printers: printer_service::Runtime::default(),
        _instance_lock: None,
        fileops: None,
        fileops_safety: Mutex::new(crate::fileops_safety::FileOpsSafety::new(2000)),
        uploads: None,
        writer: None,
        config,
        clock: Arc::new(Fixed),
        data: Mutex::new(data),
        changes: Arc::new(tokio::sync::Mutex::new(())),
        geometry: Arc::new(GeometryGate::default()),
        downloads: Arc::new(tokio::sync::Semaphore::new(4)),
        export: crate::export::Runtime::new(),
        slicer: None,
    });
    (app, session)
}
struct Fixed;
impl Clock for Fixed {
    fn now(&self) -> u64 { 100 }
}

fn request(body: String, session: Option<&Session>, origin: Option<&str>, csrf: bool) -> Request {
    let mut r = Request::builder().method("POST").uri("/api/ui-crash").header("host", "localhost:8080").header("content-type", "application/json");
    if let Some(s) = session {
        r = r.header("cookie", format!("katalog_session={}", s.token));
        if csrf { r = r.header("x-csrf-token", &s.csrf); }
    }
    if let Some(o) = origin { r = r.header("origin", o); }
    r.body(Body::from(body)).unwrap()
}
async fn status(app: &Arc<App>, req: Request) -> u16 {
    router(app.clone()).oneshot(req).await.unwrap().status().as_u16()
}
const OK: Option<&str> = Some("http://localhost:8080");

#[tokio::test]
async fn a_small_valid_report_is_accepted_with_204() {
    let (app, s) = app();
    let body = json!({"message":"boom","stack":"Error: boom\n at f (https://host/assets/index-1.js:1:2)"}).to_string();
    assert_eq!(status(&app, request(body, Some(&s), OK, true)).await, 204);
}

#[tokio::test]
async fn too_large_or_malformed_reports_are_refused() {
    let (app, s) = app();
    let big = json!({"message":"x".repeat(5000)}).to_string();
    assert_eq!(status(&app, request(big, Some(&s), OK, true)).await, 413);
    for bad in ["not json", "[]", r#"{"stack":"no message"}"#, r#"{"message":5}"#] {
        assert_eq!(status(&app, request(bad.into(), Some(&s), OK, true)).await, 400, "{bad}");
    }
}

#[tokio::test]
async fn at_most_five_reports_per_minute_per_session() {
    let (app, s) = app();
    let body = json!({"message":"boom"}).to_string();
    for _ in 0..5 {
        assert_eq!(status(&app, request(body.clone(), Some(&s), OK, true)).await, 204);
    }
    assert_eq!(status(&app, request(body, Some(&s), OK, true)).await, 429);
}

#[tokio::test]
async fn reports_need_login_csrf_and_origin_like_other_writes() {
    let (app, s) = app();
    let body = json!({"message":"boom"}).to_string();
    for (session, origin, csrf, want) in [
        (None, OK, true, 401),
        (Some(&s), OK, false, 403),
        (Some(&s), None, true, 403),
        (Some(&s), Some("http://other.test"), true, 403),
    ] {
        assert_eq!(status(&app, request(body.clone(), session, origin, csrf)).await, want);
    }
}

#[test]
fn the_log_line_is_cut_and_loses_paths() {
    let line = crate::ui_crash::line(&json!({
        "message": "m".repeat(1000),
        "stack": "Error: x\n    at f (https://host/assets/index-1.js:1:2)\n    at C:\\Users\\Anna\\app\\a.js:3:4 /home/anna/b.js:5:6",
    })).unwrap();
    assert!(line.starts_with("ui_crash message=\""));
    assert!(!line.contains("Anna") && !line.contains("anna") && !line.contains("assets"));
    assert!(line.contains("index-1.js:1:2)") && line.contains("a.js:3:4") && line.contains("b.js:5:6"));
    assert!(!line.contains('\n') && line.len() < 2000);
}

#[test]
fn the_quota_forgets_old_reports() {
    let mut t = VecDeque::new();
    assert!((0..5).all(|_| crate::ui_crash::allow(&mut t, 10)));
    assert!(!crate::ui_crash::allow(&mut t, 69));
    assert!(crate::ui_crash::allow(&mut t, 70));
}
