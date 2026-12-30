#[path = "fileops.rs"]
mod fileops;
pub(crate) use fileops::root_empty;
#[path = "hash_backfill.rs"]
mod hash_backfill;
#[path = "printer_service.rs"]
mod printer_service;
#[path = "restore.rs"]
mod restore;
#[path = "restore_upload.rs"]
pub mod restore_upload;
#[path = "uploads.rs"]
mod uploads;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_are_per_client_and_lock_does_not_extend() {
        let mut limits = Limits::default();
        for _ in 0..5 {
            limits.failure("a", 10);
        }
        assert_eq!(limits.retry("a", 10, false), Some(60));
        assert_eq!(limits.retry("a", 30, false), Some(40));
        assert_eq!(limits.retry("b", 30, false), None);
        assert_eq!(limits.retry("a", 70, false), None);
        for _ in 0..5 {
            limits.failure("a", 70);
        }
        assert_eq!(limits.retry("a", 70, false), Some(120));
    }
    #[test]
    fn limits_escalate_to_fifteen_minutes_and_global_budget_spares_sessions() {
        let mut limits = Limits::default();
        let mut now = 1000;
        for duration in [60, 120, 240, 480, 900, 60] {
            for _ in 0..5 {
                limits.failure("a", now);
            }
            assert_eq!(limits.retry("a", now, false), Some(duration));
            assert_eq!(limits.retry("a", now + duration - 1, false), Some(1));
            now += duration;
        }
        limits.success("a");
        for _ in 0..5 {
            limits.failure("a", now);
        }
        assert_eq!(limits.retry("a", now, false), Some(60));
        let mut limits = Limits::default();
        for n in 0..100 {
            limits.failure(&format!("client{n}"), 1000);
        }
        assert_eq!(limits.retry("fresh", 1000, false), Some(60));
        assert_eq!(limits.retry("fresh", 1000, true), None);
        assert_eq!(limits.retry("fresh", 1060, false), None);
        limits.pending = 100;
        assert_eq!(limits.retry("fresh", 1060, false), Some(60));
    }
    #[test]
    fn session_caps_and_expiration() {
        let mut d = Data {
            auth: None,
            sessions: HashMap::new(),
            limits: Limits::default(),
            revision: 0,
        };
        let oldest = new_session(&mut d, "one", 1000).unwrap().token;
        for t in 1001..1011 {
            new_session(&mut d, "one", t).unwrap();
        }
        assert_eq!(d.sessions.len(), 10);
        assert!(!d.sessions.contains_key(&oldest));
        for n in 0..100 {
            new_session(&mut d, &format!("client{n}"), 1100 + n).unwrap();
        }
        assert_eq!(d.sessions.len(), 100);
        cleanup(&mut d, 8400);
        assert!(d.sessions.is_empty());
        let s = new_session(&mut d, "one", 10000).unwrap();
        d.sessions.get_mut(&s.token).unwrap().seen = 53199;
        cleanup(&mut d, 53199);
        assert_eq!(d.sessions.len(), 1);
        cleanup(&mut d, 53200);
        assert!(d.sessions.is_empty());
    }
}

use crate::write::{body_limit, AuditCompletion, WriteGate, WriteProgress, WRITE_COMMANDS};
use crate::{
    config::{parse_host, Config},
    invoke::{invoke, GeometryGate},
    password::{self, AuthFile},
};
use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Request, State},
    http::{header, HeaderMap, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use katalog_core::error_code::ErrorCode;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tower::{Layer, ServiceExt};
use tower_http::limit::RequestBodyLimitLayer;

pub trait Clock: Send + Sync {
    fn now(&self) -> u64;
    /// Seconds from a clock that never jumps; expiry that must not be fooled by
    /// a wall-clock change uses this one. Tests that fake `now` get it for free.
    fn monotonic(&self) -> u64 {
        self.now()
    }
}
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }
    fn monotonic(&self) -> u64 {
        static START: std::sync::LazyLock<std::time::Instant> =
            std::sync::LazyLock::new(std::time::Instant::now);
        START.elapsed().as_secs()
    }
}
/// Tests can provide both time and a peer without opening any sockets.
#[derive(Clone)]
pub struct ClientAddress(pub String);
pub struct AppConfig {
    pub config: Config,
    pub auth: Option<AuthFile>,
    pub clock: Arc<dyn Clock>,
}
struct SessionValidity {
    revision: std::sync::atomic::AtomicU64,
    expires: std::sync::atomic::AtomicU64,
}
impl SessionValidity {
    fn new(now: u64) -> Arc<Self> {
        Arc::new(Self {
            revision: std::sync::atomic::AtomicU64::new(1),
            expires: std::sync::atomic::AtomicU64::new(now + 7200),
        })
    }
    fn revoke(&self) {
        self.revision
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }
    fn valid(&self, now: u64) -> bool {
        use std::sync::atomic::Ordering::Acquire;
        if now >= self.expires.load(Acquire) {
            let _ =
                self.revision
                    .compare_exchange(1, 2, std::sync::atomic::Ordering::AcqRel, Acquire);
        }
        self.revision.load(Acquire) == 1
    }
}
#[derive(Clone)]
struct Session {
    token: String,
    validity: Arc<SessionValidity>,
    csrf: String,
    client: String,
    created: u64,
    seen: u64,
    bucket: crate::write::Bucket,
    /// Start times of the recent printer connection tests (see `printer_service::allow_test`).
    printer_tests: VecDeque<u64>,
    /// The password was given for a permanent delete; further ones in this sign-in need only the button.
    delete_confirmed: bool,
}
#[derive(Default)]
struct Failure {
    times: VecDeque<u64>,
    until: u64,
    strikes: u32,
    last_failure: Option<u64>,
    running: usize,
}
#[derive(Default)]
struct Limits {
    clients: HashMap<String, Failure>,
    global: VecDeque<u64>,
    pending: usize,
    /// Recent browser crash reports per session token (or client address without login).
    crash_reports: HashMap<String, VecDeque<u64>>,
}
impl Limits {
    fn prune(&mut self, now: u64) {
        self.clients.retain(|_, f| {
            while f
                .times
                .front()
                .is_some_and(|t| now.saturating_sub(*t) >= 600)
            {
                f.times.pop_front();
            }
            f.running > 0
                || f.until > now
                || !f.times.is_empty()
                || f.last_failure.is_some_and(|t| now.saturating_sub(t) < 600)
        });
    }
    fn reserve(&mut self, client: &str, now: u64, existing: bool) -> Result<(), u64> {
        if let Some(t) = self.retry(client, now, existing) {
            return Err(t);
        }
        if !self.clients.contains_key(client) && self.clients.len() >= 10_000 {
            let victim = self
                .clients
                .iter()
                .filter(|(_, f)| f.until <= now && f.running == 0)
                .min_by_key(|(_, f)| f.last_failure)
                .map(|(key, _)| key.clone());
            if let Some(key) = victim {
                self.clients.remove(&key);
            } else {
                return Err(1);
            }
        }
        self.clients.entry(client.into()).or_default().running += 1;
        if !existing {
            self.pending += 1;
        }
        Ok(())
    }
    fn release(&mut self, client: &str, existing: bool) {
        if let Some(f) = self.clients.get_mut(client) {
            f.running -= 1;
        }
        if !existing {
            self.pending -= 1;
        }
    }
    fn retry(&mut self, client: &str, now: u64, existing: bool) -> Option<u64> {
        self.prune(now);
        while self
            .global
            .front()
            .is_some_and(|t| now.saturating_sub(*t) >= 60)
        {
            self.global.pop_front();
        }
        if let Some(f) = self.clients.get(client) {
            if f.until > now {
                return Some(f.until - now);
            }
            if f.running >= 2 || f.times.len() + f.running >= 5 {
                return Some(1);
            }
        }
        if !self.clients.contains_key(client)
            && self.clients.len() >= 10_000
            && !self
                .clients
                .values()
                .any(|f| f.until <= now && f.running == 0)
        {
            return Some(1);
        }
        if !existing && self.global.len() + self.pending >= 100 {
            return Some(60);
        }
        None
    }
    fn failure(&mut self, client: &str, now: u64) {
        self.prune(now);
        self.global.push_back(now);
        let f = self.clients.entry(client.into()).or_default();
        while f
            .times
            .front()
            .is_some_and(|t| now.saturating_sub(*t) >= 600)
        {
            f.times.pop_front();
        }
        f.last_failure = Some(now);
        f.times.push_back(now);
        if f.times.len() >= 5 {
            f.until = now + (60u64.saturating_mul(1u64 << f.strikes.min(4))).min(900);
            f.strikes = f.strikes.saturating_add(1);
            f.times.clear();
        }
    }
    fn success(&mut self, client: &str) {
        if let Some(f) = self.clients.get_mut(client) {
            let running = f.running;
            *f = Failure {
                running,
                ..Failure::default()
            };
        }
    }
}
struct Data {
    auth: Option<AuthFile>,
    sessions: HashMap<String, Session>,
    limits: Limits,
    revision: u64,
}
struct App {
    restore: restore_upload::Runtime,
    fileops: Option<Arc<fileops::Runtime>>,
    fileops_safety: Mutex<crate::fileops_safety::FileOpsSafety>,
    uploads: Option<Arc<uploads::Runtime>>,
    events: Arc<Mutex<uploads::Hub>>,
    printers: printer_service::Runtime,
    writer: Option<WriteGate>,
    config: Config,
    clock: Arc<dyn Clock>,
    data: Mutex<Data>,
    changes: Arc<tokio::sync::Mutex<()>>,
    geometry: Arc<GeometryGate>,
    downloads: Arc<tokio::sync::Semaphore>,
    export: crate::export::Runtime,
    slicer: Option<Arc<crate::slicer::Slicer>>,
    _instance_lock: Option<katalog_core::db::instance_lock::InstanceLock>,
}
pub(crate) fn error(status: u16, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"message":message,"expected":status<500})),
    )
        .into_response()
}
/// Body of an error whose `message` is a registered code. The interface owns the
/// wording; `params` carry data only (names, numbers), never words and never
/// server paths, and are left out when empty so plain codes keep the short form.
pub(crate) fn coded_body(status: u16, code: ErrorCode, params: &[String]) -> serde_json::Value {
    let mut body = json!({"message": code.as_str(), "expected": status < 500});
    if !params.is_empty() {
        body["params"] = json!(params);
    }
    body
}
pub(crate) fn error_coded(status: u16, code: ErrorCode, params: &[String]) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(coded_body(status, code, params)),
    )
        .into_response()
}
/// 403 for a session that still has to replace its initial password. The `code`
/// field is what the web client keys on to show the password change screen.
fn password_change_required() -> Response {
    let mut body = coded_body(403, ErrorCode::WebPasswordChangeRequired, &[]);
    body["code"] = json!("password_change_required");
    (StatusCode::FORBIDDEN, Json(body)).into_response()
}
fn boxed_coded(status: u16, code: ErrorCode, params: &[String]) -> Box<Response> {
    Box::new(error_coded(status, code, params))
}
fn random_token() -> Result<String, Box<Response>> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| boxed_coded(500, ErrorCode::WebServerInternal, &[]))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn event(kind: &str, client: &str, now: u64) {
    eprintln!("Anmeldung: {kind}; Client={client}; Zeit={now}");
}

pub async fn initialize(mut config: Config) -> Result<Router, String> {
    crate::config::validate_upload_config(&mut config)?;
    validate_write_config(&config)?;
    let (instance_lock, writer) = open_locked(&config).await?;
    let auth = if config.allow_no_auth {
        eprintln!("WARNUNG: Anmeldung und CSRF sind ausgeschaltet (nur Loopback)!");
        None
    } else {
        Some(
            password::bootstrap(
                &config.auth_file,
                config.password.take(),
                config.password_file.take(),
            )
            .await?,
        )
    };
    let step = step_worker().await;
    build_app_with_writer(
        AppConfig {
            config,
            auth,
            clock: Arc::new(SystemClock),
        },
        writer,
        instance_lock,
        step,
    )
}
/// Read-only convenience builder. Fallible write startup uses `try_build_app`.
pub fn build_app(config: AppConfig) -> Router {
    assert!(
        !config.config.write && config.config.upload.is_none(),
        "use try_build_app for write/upload mode"
    );
    let instance_lock =
        katalog_core::db::instance_lock::InstanceLock::from_env(&config.config.db_path, "server")
            .expect("catalog lock");
    crate::restore_journal::recover(&config.config).expect("restoreRecoveryFailed");
    build_app_with_writer(
        config,
        None,
        instance_lock,
        crate::step_worker::StepWorker::disabled(),
    )
    .expect("read-only startup")
}
fn validate_write_config(config: &Config) -> Result<(), String> {
    crate::config::validate_fileops_config(config)?;
    if config.write
        && (config.allow_no_auth || config.allowed_hosts.as_ref().is_none_or(|h| h.is_empty()))
    {
        return Err("Schreibmodus erfordert Anmeldung und Hostliste".into());
    }
    Ok(())
}
async fn open_catalog(config: &Config) -> Result<Option<WriteGate>, String> {
    let path = config.db_path.clone();
    let write = config.write;
    tokio::task::spawn_blocking(move || {
        if write {
            katalog_core::db::open_read_write(&path).map(|c| {
                katalog_core::db::refresh_render_lighting(&c);
                Some(WriteGate::new(c))
            })
        } else {
            katalog_core::db::open_read_only(&path).map(|_| None)
        }
    })
    .await
    .map_err(|_| "Katalogprüfung fehlgeschlagen".to_string())?
    .map_err(|e| {
        if write {
            format!("Katalog kann nicht schreibend geöffnet werden: {e}")
        } else {
            format!("Katalog kann nicht nur lesend geöffnet werden: {e}")
        }
    })
}
/// Takes the catalog lock, creates a missing catalog or upgrades an older one, then opens it.
/// A file that cannot be used at all is rejected without leaving a lock file behind.
async fn open_locked(
    config: &Config,
) -> Result<
    (
        Option<katalog_core::db::instance_lock::InstanceLock>,
        Option<WriteGate>,
    ),
    String,
> {
    let prepared = config.clone();
    let lock = tokio::task::spawn_blocking(move || crate::catalog_start::prepare(&prepared))
        .await
        .map_err(|_| "Katalogprüfung fehlgeschlagen".to_string())??;
    Ok((lock, open_catalog(config).await?))
}
pub async fn try_build_app(mut config: AppConfig) -> Result<Router, String> {
    crate::config::validate_upload_config(&mut config.config)?;
    validate_write_config(&config.config)?;
    if config.config.write && config.auth.is_none() {
        return Err("Anmeldung fehlt".into());
    }
    let (instance_lock, writer) = open_locked(&config.config).await?;
    build_app_with_writer(
        config,
        writer,
        instance_lock,
        crate::step_worker::StepWorker::disabled(),
    )
}

fn geometry_gate(config: &Config, step: crate::step_worker::StepWorker) -> GeometryGate {
    let upload_excluded = config.upload.iter().map(|u| u.dir.clone()).collect();
    let mut gate = GeometryGate::with_step(step).with_report_excluded(upload_excluded);
    gate.companion_max_bytes = config.companion_max_bytes;
    gate
}

fn build_app_with_writer(
    config: AppConfig,
    writer: Option<WriteGate>,
    instance_lock: Option<katalog_core::db::instance_lock::InstanceLock>,
    step: crate::step_worker::StepWorker,
) -> Result<Router, String> {
    // Imports (upload, source folders, archives, disk comparison) may not create more tags than the web write path allows.
    katalog_core::db::set_auto_tag_limit(katalog_core::write::web::MAX_TAGS);
    let uploads = uploads::initialize(&config.config)?;
    restore_upload::initialize(&config.config).map_err(|e| format!("restore staging: {e}"))?;
    crate::export::sweep_stale(&config.config.db_path);
    let fileops = if let Some(writer) = &writer {
        crate::fileops_startup::prepare(
            &config.config,
            writer.conn.clone(),
            uploads.as_ref().map(|r| r.store.clone()),
        )?
        .map(|ops| Arc::new(fileops::Runtime::new(ops)))
    } else {
        crate::fileops_startup::check_readonly(&config.config)?;
        None
    };
    // Journal recovery compares whole file rows, including their old folder assignment.
    if let Some(writer) = &writer {
        let conn = writer.conn.lock().unwrap_or_else(|e| e.into_inner());
        katalog_core::db::repair_missing_folders(&conn);
    }
    uploads::reconcile(&config.config, uploads.as_ref())?;
    let fileops_safety = Mutex::new(crate::fileops_safety::FileOpsSafety::new(
        config.config.file_ops_daily_limit as usize,
    ));
    let slicer = config
        .config
        .slicer_links
        .map(|ttl| crate::slicer::Slicer::new(ttl).map(Arc::new))
        .transpose()?;
    let geometry = geometry_gate(&config.config, step);
    let app = Arc::new(App {
        restore: restore_upload::Runtime::default(),
        events: uploads.as_ref().map(|r| r.hub.clone()).unwrap_or_default(),
        printers: printer_service::Runtime::default(),
        _instance_lock: instance_lock,
        slicer,
        fileops,
        fileops_safety,
        uploads,
        writer,
        config: config.config,
        clock: config.clock,
        data: Mutex::new(Data {
            auth: config.auth,
            sessions: HashMap::new(),
            limits: Limits::default(),
            revision: 0,
        }),
        changes: Arc::new(tokio::sync::Mutex::new(())),
        geometry: Arc::new(geometry),
        downloads: Arc::new(tokio::sync::Semaphore::new(4)),
        export: crate::export::Runtime::new(),
    });
    if app.config.write {
        restore_upload::start_cleanup(&app);
    }
    printer_service::start(&app);
    fileops::disk_start_sync::start(&app);
    hash_backfill::start(&app);
    Ok(router(app))
}
/// The STEP worker is this binary itself; the probe runs once at start, so a host where the
/// sandbox cannot be set up simply offers no STEP preview.
async fn step_worker() -> crate::step_worker::StepWorker {
    use crate::step_worker::{Limits, StepWorker};
    if !cfg!(feature = "step-preview") {
        return StepWorker::disabled();
    }
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("STEP-Vorschau deaktiviert: eigenes Programm nicht auffindbar");
        return StepWorker::disabled();
    };
    tokio::task::spawn_blocking(move || StepWorker::start(exe, Limits::default()))
        .await
        .unwrap_or_else(|_| StepWorker::disabled())
}
fn router(app: Arc<App>) -> Router {
    Router::new()
        .fallback(dispatch)
        .layer(middleware::from_fn_with_state(app.clone(), protect))
        .with_state(app)
}
fn secure(app: &App, h: &HeaderMap) -> bool {
    app.config.trust_proxy
        && h.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https")
}
fn client_key(ip: std::net::IpAddr) -> String {
    match ip {
        std::net::IpAddr::V4(ip) => ip.to_string(),
        std::net::IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => ip.to_string(),
            None => {
                let prefix = u128::from(ip) & (u128::MAX << 64);
                format!("{}/64", std::net::Ipv6Addr::from(prefix))
            }
        },
    }
}
/// Address of the directly connected peer (test stand-in or real socket).
/// `katalog-server health` sends a forwarded-for header from the loopback address; warning that
/// 127.0.0.1 is not a trusted proxy would only mislead (and invite trusting every local process).
fn is_own_health_check(path: &str, peer: std::net::IpAddr) -> bool {
    path == "/api/health" && peer.to_canonical().is_loopback()
}
#[cfg(test)]
mod own_health_check_tests {
    use super::is_own_health_check;
    #[test]
    fn only_loopback_requests_to_the_health_path_are_exempt_from_the_warning() {
        let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
        assert!(is_own_health_check("/api/health", ip("127.0.0.1")));
        assert!(is_own_health_check("/api/health", ip("::ffff:127.0.0.1")));
        assert!(!is_own_health_check("/api/session", ip("127.0.0.1")));
        assert!(!is_own_health_check("/api/health", ip("172.18.0.1")));
    }
}
fn peer_ip(req: &Request) -> Option<std::net::IpAddr> {
    if let Some(p) = req.extensions().get::<ClientAddress>() {
        return p
            .0
            .parse::<std::net::IpAddr>()
            .ok()
            .or_else(|| p.0.parse::<SocketAddr>().ok().map(|s| s.ip()));
    }
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|p| p.0.ip())
}
/// Forwarded headers count only for a direct peer listed in KATALOG_TRUSTED_PROXIES.
fn via_trusted_proxy(app: &App, req: &Request) -> bool {
    app.config.trust_proxy && peer_ip(req).is_some_and(|ip| app.config.trusted_proxies.contains(ip))
}
/// Walks X-Forwarded-For from the right (the hop the trusted proxy saw) and returns
/// the first address that is not itself a trusted proxy. Entries to its left are
/// client-controlled and never read. If every hop is a trusted proxy, the leftmost is used.
fn forwarded_client(app: &App, h: &HeaderMap) -> Option<std::net::IpAddr> {
    let mut entries = Vec::new();
    for value in h.get_all("x-forwarded-for") {
        entries.extend(value.to_str().ok()?.split(','));
    }
    let mut last = None;
    for entry in entries.into_iter().rev() {
        let entry = entry.trim();
        let ip = entry
            .parse::<std::net::IpAddr>()
            .ok()
            .or_else(|| entry.parse::<SocketAddr>().ok().map(|s| s.ip()))?;
        if !app.config.trusted_proxies.contains(ip) {
            return Some(ip);
        }
        last = Some(ip);
    }
    last
}
fn client(app: &App, req: &Request) -> Result<String, Box<Response>> {
    if via_trusted_proxy(app, req) {
        let ip = forwarded_client(app, req.headers())
            .ok_or_else(|| boxed_coded(400, ErrorCode::WebProxyHeaderInvalid, &[]))?;
        return Ok(client_key(ip));
    }
    if let Some(p) = req.extensions().get::<ClientAddress>() {
        return Ok(p.0.parse().map(client_key).unwrap_or_else(|_| p.0.clone()));
    }
    Ok(req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|p| client_key(p.0.ip()))
        .unwrap_or_else(|| "unknown".into()))
}
fn request_host(h: &HeaderMap) -> Result<(String, Option<u16>), Box<Response>> {
    if h.get_all(header::HOST).iter().count() != 1 {
        return Err(boxed_coded(400, ErrorCode::WebHostHeaderInvalid, &[]));
    }
    parse_host(
        h.get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| boxed_coded(400, ErrorCode::WebHostHeaderInvalid, &[]))?,
    )
    .map_err(|_| boxed_coded(400, ErrorCode::WebHostHeaderInvalid, &[]))
}
fn origin_ok(app: &App, h: &HeaderMap) -> bool {
    let Some(origin) = h.get(header::ORIGIN) else {
        return true;
    };
    if h.get_all(header::ORIGIN).iter().count() != 1 {
        return false;
    }
    if origin.to_str().ok().is_none_or(|s| {
        s.split_once("://")
            .is_none_or(|(_, a)| a.contains(['/', '?', '#']))
    }) {
        return false;
    }
    let Some(uri) = origin
        .to_str()
        .ok()
        .and_then(|s| s.parse::<axum::http::Uri>().ok())
    else {
        return false;
    };
    let scheme = if secure(app, h) { "https" } else { "http" };
    if uri.scheme_str() != Some(scheme) || uri.path_and_query().is_some_and(|p| p.as_str() != "/") {
        return false;
    }
    let Some(authority) = uri.authority() else {
        return false;
    };
    let Ok((oh, op)) = parse_host(authority.as_str()) else {
        return false;
    };
    let Ok((rh, rp)) = request_host(h) else {
        return false;
    };
    let default = if scheme == "https" { 443 } else { 80 };
    oh == rh && op.unwrap_or(default) == rp.unwrap_or(default)
}
async fn limited(req: Request, next: Next, limit: usize) -> Response {
    let service = tower::service_fn(
        move |request: axum::http::Request<tower_http::body::Limited<Body>>| {
            let next = next.clone();
            async move { Ok::<_, std::convert::Infallible>(next.run(request.map(Body::new)).await) }
        },
    );
    RequestBodyLimitLayer::new(limit)
        .layer(service)
        .oneshot(req)
        .await
        .unwrap()
        .map(Body::new)
}
async fn protect(State(app): State<Arc<App>>, mut req: Request, next: Next) -> Response {
    // A peer outside KATALOG_TRUSTED_PROXIES cannot vouch for anything: its forwarded headers
    // are dropped before any code (client address, HTTPS, host check) can read them.
    if app.config.trust_proxy && !via_trusted_proxy(&app, &req) {
        let forwarded = req.headers().keys().any(|k| k.as_str().starts_with("x-forwarded-") || k.as_str() == "forwarded");
        let own_health_check = peer_ip(&req).is_some_and(|ip| is_own_health_check(req.uri().path(), ip));
        if let Some(line) = (forwarded && !own_health_check).then(|| peer_ip(&req)).flatten().and_then(|ip| app.config.trusted_proxies.note_untrusted(ip)) {
            eprintln!("{line}");
        }
        for name in ["x-forwarded-for", "x-forwarded-proto", "x-forwarded-host", "x-forwarded-port", "forwarded", "x-real-ip"] {
            req.headers_mut().remove(name);
        }
    }
    let command = req.uri().path().strip_prefix("/api/invoke/").unwrap_or("").to_owned();
    let companion_upload = req.uri().path() == COMPANION_UPLOAD;
    let restore = req.uri().path() == restore::ROUTE || req.uri().path() == restore_upload::UPLOAD || req.uri().path().starts_with(restore_upload::DELETE_PREFIX);
    let fileops_disabled = (crate::write::FILE_OPS_COMMANDS.contains(&command.as_str()) || companion_upload) && !app.config.file_ops;
    let upload = req.uri().path() == "/api/upload" && app.uploads.is_some();
    let write_command = WRITE_COMMANDS.contains(&command.as_str());
    let write = (write_command || upload || companion_upload || restore) && app.config.write;
    let ui_crash = req.uri().path() == crate::ui_crash::ROUTE;
    let limit = if ui_crash { crate::ui_crash::MAX_BODY } else if req.uri().path() == restore::ROUTE { 65536 } else if restore { restore_upload::MAX_ZIP_BYTES } else if upload { app.config.upload.as_ref().unwrap().max_bytes as usize } else if write || command == "preview_printer_job" { body_limit(&command) } else { 65536 };
    let audit_name = if companion_upload { crate::write::ROUTE_WRITES[0] } else if req.uri().path() == restore::ROUTE { "backup_restore" } else if restore { if req.method() == Method::DELETE { "backup_discard" } else { "backup_upload" } } else { command.as_str() };
    let mut audit = (write && !upload).then(|| AuditCompletion::new(audit_name, req.headers(), cookie_name(secure(&app, req.headers())), app.clock.now()));
    if let Some(audit) = &audit { req.extensions_mut().insert(audit.progress.clone()); }

    let upload_audit_name=if uploads::command(&command){Some(command.as_str())}else{match req.uri().path(){"/api/upload"=>Some("upload"),"/api/uploads"=>Some("list_uploads"),"/api/events"=>Some("events"),_=>None}};
    let mut upload_audit=upload_audit_name.filter(|_|app.uploads.is_some()).map(|name|uploads::RequestAudit::new(name,req.headers().get(header::CONTENT_LENGTH).and_then(|v|v.to_str().ok()).and_then(|s|s.parse().ok()).unwrap_or(0),app.clock.now()));
    let api = req.uri().path().starts_with("/api/");
    let mut response = if fileops_disabled { fileops::failure(404,"fileops_disabled") } else { match request_host(req.headers()) {
        Err(e) => if write { error_coded(403, ErrorCode::WebHostHeaderInvalid, &[]) } else { *e },
        Ok(host) => {
            let allowed = app.config.allowed_hosts.as_ref().is_none_or(|list| {
                list.iter().any(|s| {
                    parse_host(s).ok().is_some_and(|(name, port)| {
                        name == host.0
                            && port.unwrap_or(if secure(&app, req.headers()) { 443 } else { 80 })
                                == host.1.unwrap_or(if secure(&app, req.headers()) {
                                    443
                                } else {
                                    80
                                })
                    })
                })
            });
            if !allowed {
                error_coded(if write { 403 } else { 421 }, ErrorCode::WebHostNotAllowed, &[])
            } else if req.method() != Method::GET && req.method() != Method::POST && !(restore && req.method() == Method::DELETE) && !(req.method() == Method::HEAD && req.uri().path().starts_with(crate::slicer::PREFIX)) {
                error_coded(405, ErrorCode::WebMethodNotAllowed, &[])
            } else if (req.method() == Method::POST || (restore && req.method() == Method::DELETE))
                && !app.config.allow_no_auth
                && (!origin_ok(&app, req.headers()) || ((write || ui_crash) && !req.headers().contains_key(header::ORIGIN)))
            {
                error_coded(403, ErrorCode::WebOriginNotAllowed, &[])
            } else if companion_upload {
                // The body streams to disk with its own idle limit; a huge file may take hours.
                tokio::time::timeout(std::time::Duration::from_secs(6 * 3600 + 60), next.run(req)).await.unwrap_or_else(|_| error(408, "upload_timeout"))
            } else if upload {
                tokio::time::timeout(std::time::Duration::from_secs(3600), next.run(req)).await.unwrap_or_else(|_| error(408,"upload_timeout"))
            } else if restore || req.uri().path() == "/api/backup/export" {
                // Preparing the archive scales with the catalog size; only the
                // response head is bounded here, the body streams afterwards.
                tokio::time::timeout(std::time::Duration::from_secs(600), limited(req, next, limit))
                    .await
                    .unwrap_or_else(|_| error_coded(408, ErrorCode::WebRequestTimeout, &[]))
            } else if req.uri().path() == "/api/invoke/get_model_geometry" {
                // Geometry processing has its own bounded admission; its body
                // still has the same 15-second read deadline as other routes.
                limited(req, next, limit).await
            } else {
                tokio::time::timeout(std::time::Duration::from_secs(if write { 30 } else { 15 }), limited(req, next, limit))
                    .await
                    .unwrap_or_else(|_| {
                        error_coded(408, deadline_code(&command), &[])
                    })
            }
        }
    }};
    if let Some(audit) = &mut audit { audit.status = response.status().as_u16(); }
    if let Some(audit) = &mut upload_audit { audit.status = response.status().as_u16(); }
    for (name, value) in [
        (
            "content-security-policy",
            "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; img-src 'self' data: blob:; font-src 'self'",
        ),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        // Same-origin only: no other site may embed or load these answers or keep a window handle.
        // Our own page (images, downloads, previews) is same-origin and unaffected.
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
        // Nothing here needs a device or sensor; clipboard-write and fullscreen stay at their defaults.
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), usb=(), serial=(), hid=(), midi=(), payment=(), display-capture=(), accelerometer=(), gyroscope=(), magnetometer=(), xr-spatial-tracking=()",
        ),
    ] {
        response.headers_mut().insert(name, value.parse().unwrap());
    }
    if api {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    }
    response
}
fn cookie_name(secure: bool) -> &'static str {
    if secure {
        "__Host-katalog_session"
    } else {
        "katalog_session"
    }
}
fn cookie(token: &str, secure: bool, delete: bool) -> String {
    format!(
        "{}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}{}",
        cookie_name(secure),
        token,
        if delete { 0 } else { 43200 },
        if secure { "; Secure" } else { "" }
    )
}
fn with_cookie(mut response: Response, token: &str, secure: bool, delete: bool) -> Response {
    response.headers_mut().insert(
        header::SET_COOKIE,
        cookie(token, secure, delete).parse().unwrap(),
    );
    response
}
fn cleanup(data: &mut Data, now: u64) {
    data.sessions.retain(|_, s| {
        let valid = now.saturating_sub(s.created) < 43200 && now.saturating_sub(s.seen) < 7200;
        if !valid {
            s.validity.revoke();
        }
        valid
    });
}
fn session(app: &App, h: &HeaderMap, now: u64) -> Option<Session> {
    lookup_session(app, h, now, true)
}
fn lookup_session(app: &App, h: &HeaderMap, now: u64, touch: bool) -> Option<Session> {
    let mut data = app.data.lock().unwrap();
    cleanup(&mut data, now);
    let name = cookie_name(secure(app, h));
    let token = h
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|s| s.trim().split_once('='))
        .find(|(n, _)| *n == name)?
        .1;
    let session = data.sessions.get_mut(token)?;
    if touch && now.saturating_sub(session.seen) >= 60 {
        session.seen = now;
        session.validity.expires.store(
            (now + 7200).min(session.created + 43200),
            std::sync::atomic::Ordering::Release,
        );
    }
    Some(session.clone())
}
fn revoke_session(data: &mut Data, token: &str) {
    if let Some(session) = data.sessions.remove(token) {
        session.validity.revoke();
    }
}
fn new_session(data: &mut Data, client: &str, now: u64) -> Result<Session, Box<Response>> {
    let s = Session {
        token: random_token()?,
        validity: SessionValidity::new(now),
        csrf: random_token()?,
        client: client.into(),
        created: now,
        seen: now,
        bucket: crate::write::Bucket::new(now),
        printer_tests: VecDeque::new(),
        delete_confirmed: false,
    };
    cleanup(data, now);
    if data
        .sessions
        .values()
        .filter(|s| s.client == client)
        .count()
        >= 10
    {
        if let Some(key) = data
            .sessions
            .values()
            .filter(|s| s.client == client)
            .min_by_key(|s| s.created)
            .map(|s| s.token.clone())
        {
            revoke_session(data, &key);
        }
    }
    if data.sessions.len() >= 100 {
        if let Some(key) = data
            .sessions
            .values()
            .min_by_key(|s| s.created)
            .map(|s| s.token.clone())
        {
            revoke_session(data, &key);
        }
    }
    data.sessions.insert(s.token.clone(), s.clone());
    Ok(s)
}
fn retry_response(seconds: u64) -> Response {
    let mut r = error_coded(429, ErrorCode::WebTooManyAttempts, &[]);
    r.headers_mut()
        .insert(header::RETRY_AFTER, seconds.to_string().parse().unwrap());
    r
}
// A request past its deadline names the drive for everything that waits on the file storage.
fn deadline_code(command: &str) -> ErrorCode {
    if command == "disk_sync_report" || crate::write::FILE_OPS_COMMANDS.contains(&command) {
        ErrorCode::StorageTimeout
    } else {
        ErrorCode::WebRequestTimeout
    }
}
async fn read_body(body: Body) -> Result<axum::body::Bytes, Box<Response>> {
    read_body_limit(body, 65536).await
}
async fn read_body_limit(body: Body, limit: usize) -> Result<axum::body::Bytes, Box<Response>> {
    read_body_deadline(body, limit, 15).await
}
async fn read_body_deadline(
    body: Body,
    limit: usize,
    seconds: u64,
) -> Result<axum::body::Bytes, Box<Response>> {
    tokio::time::timeout(
        std::time::Duration::from_secs(seconds),
        to_bytes(body, limit),
    )
    .await
    .map_err(|_| boxed_coded(408, ErrorCode::WebRequestTimeout, &[]))?
    .map_err(|_| boxed_coded(413, ErrorCode::WebBodyTooLarge, &[]))
}
async fn json_body(body: Body, limit: usize, seconds: u64) -> Result<Value, Box<Response>> {
    let bytes = read_body_deadline(body, limit, seconds).await?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| boxed_coded(400, ErrorCode::ReqInvalidArguments, &[]))?;
    if !value.is_object() {
        return Err(boxed_coded(400, ErrorCode::ReqInvalidArguments, &[]));
    }
    Ok(value)
}
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, Box<Response>> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| boxed_coded(400, ErrorCode::ReqInvalidArguments, &[]))
}
/// Query of the STL download: `plate=<positive number>` and `format=ascii|binary`, each at most
/// once, in any order; anything else is an error.
fn stl_query(query: Option<&str>) -> Result<(Option<u32>, katalog_core::stl::StlFormat), ()> {
    let mut plate = None;
    let mut format = None;
    for pair in query
        .filter(|q| !q.is_empty())
        .into_iter()
        .flat_map(|q| q.split('&'))
    {
        match pair.split_once('=').ok_or(())? {
            ("plate", value) if plate.is_none() => {
                if value.is_empty() || value.len() > 6 || !value.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(());
                }
                plate = Some(value.parse::<u32>().ok().filter(|n| *n > 0).ok_or(())?);
            }
            ("format", "ascii") if format.is_none() => {
                format = Some(katalog_core::stl::StlFormat::Ascii)
            }
            ("format", "binary") if format.is_none() => {
                format = Some(katalog_core::stl::StlFormat::Binary)
            }
            _ => return Err(()),
        }
    }
    Ok((plate, format.unwrap_or_default()))
}
async fn dispatch(State(app): State<Arc<App>>, req: Request) -> Response {
    let now = app.clock.now();
    let path = req.uri().path().to_owned();
    let uri_query = req.uri().query().map(str::to_owned);
    let method = req.method().clone();
    let command = path.strip_prefix("/api/invoke/").unwrap_or("");
    let restore = path == restore::ROUTE
        || path == restore_upload::UPLOAD
        || path.starts_with(restore_upload::DELETE_PREFIX);
    if restore && !matches!(method, Method::POST | Method::DELETE) {
        return error_coded(405, ErrorCode::WebMethodNotAllowed, &[]);
    }
    if crate::write::FILE_OPS_COMMANDS.contains(&command) && !app.config.file_ops {
        return fileops::failure(404, "fileops_disabled");
    }
    if path == COMPANION_UPLOAD && !app.config.file_ops {
        return fileops::failure(404, "fileops_disabled");
    }
    if path == COMPANION_UPLOAD && !app.config.write {
        return error_coded(404, ErrorCode::WebCommandUnavailable, &[]);
    }
    let is_write = WRITE_COMMANDS.contains(&command);
    let upload_route = matches!(
        path.as_str(),
        "/api/upload" | "/api/uploads" | "/api/events"
    ) || uploads::command(command);
    if upload_route && path != "/api/events" && app.uploads.is_none() {
        return error(404, "upload_disabled");
    }
    if is_write && !app.config.write {
        return error_coded(404, ErrorCode::WebCommandUnavailable, &[]);
    }
    if command == crate::slicer::COMMAND && app.slicer.is_none() {
        return error_coded(404, ErrorCode::WebCommandUnavailable, &[]);
    }
    // Handled before the static fallback and before any session lookup: the
    // signed link is the only credential and must neither read nor set cookies.
    if path.starts_with(crate::slicer::PREFIX) {
        let Some(slicer) = &app.slicer else {
            return error_coded(404, ErrorCode::WebNotFound, &[]);
        };
        let peer = match client(&app, &req) {
            Ok(peer) => peer,
            Err(e) => return *e,
        };
        return crate::slicer::download(
            slicer,
            crate::slicer::Catalog {
                barrier: app.geometry.barrier.clone(),
                db_path: app.config.db_path.clone(),
                roots: app.config.roots.clone(),
            },
            &path,
            &method,
            req.headers(),
            &peer,
            now,
        )
        .await;
    }
    let audit = req.extensions().get::<Arc<WriteProgress>>().cloned();
    let download_id = path
        .strip_prefix("/api/files/")
        .and_then(|p| p.strip_suffix("/download"))
        .filter(|id| !id.contains('/'));
    let companion_id = path
        .strip_prefix("/api/companions/")
        .and_then(|p| p.strip_suffix("/download"))
        .filter(|id| !id.contains('/'));
    let stl_id = path
        .strip_prefix("/api/files/")
        .and_then(|p| p.strip_suffix("/stl"))
        .filter(|id| !id.contains('/'));
    // Reserve the complete API namespace, including unknown routes, before SPA fallback.
    if path == "/api" || path.starts_with("/api/") {
        if !matches!(
            path.as_str(),
            "/api/health" | "/api/session" | "/api/login" | "/api/logout" | "/api/password" | "/api/upload" | "/api/uploads" | "/api/events" | "/api/backup/export" | COMPANION_UPLOAD | crate::ui_crash::ROUTE
        ) && !path.starts_with("/api/invoke/")
            && !restore
            && download_id.is_none()
            && companion_id.is_none()
            && stl_id.is_none()
        {
            return error_coded(404, ErrorCode::WebNotFound, &[]);
        }
    } else {
        if method != Method::GET {
            return error_coded(405, ErrorCode::WebMethodNotAllowed, &[]);
        }
        if let Some(root) = &app.config.static_dir {
            return crate::static_files::serve(root.clone(), path).await;
        }
    }

    let peer = match client(&app, &req) {
        Ok(peer) => peer,
        Err(e) => return *e,
    };
    let headers = req.headers().clone();
    let is_secure = secure(&app, &headers);
    let current = if path == "/api/events" {
        lookup_session(&app, &headers, now, false)
    } else {
        session(&app, &headers, now)
    };
    if upload_route {
        let Some(s) = &current else {
            return error(401, "session_required");
        };
        if !uploads::authenticated(&app, s) {
            return error(403, "password_change_required");
        }
        if path == "/api/events" || path == "/api/uploads" {
            if method != Method::GET {
                return error(405, "method");
            }
            if path == "/api/events" {
                return uploads::events(app, s.clone(), &headers).await;
            }
            return uploads::list(app.uploads.as_ref().unwrap().clone(), &app.geometry.barrier)
                .await;
        }
        if method != Method::POST {
            return error(405, "method");
        }
    }
    if download_id.is_some()
        || companion_id.is_some()
        || stl_id.is_some()
        || path == "/api/backup/export"
    {
        if method != Method::GET {
            return error_coded(405, ErrorCode::WebMethodNotAllowed, &[]);
        }
        // Same rule for both file-like routes: a session is required unless the
        // server runs in the loopback-only no-login mode.
        if !app.config.allow_no_auth {
            if current.is_none() {
                return error_coded(401, ErrorCode::WebLoginRequired, &[]);
            }
            if app
                .data
                .lock()
                .unwrap()
                .auth
                .as_ref()
                .is_some_and(|a| a.must_change)
            {
                return password_change_required();
            }
        }
        if path == "/api/backup/export" {
            let key = current.as_ref().map_or(peer.clone(), |s| s.token.clone());
            let session = current
                .as_ref()
                .map_or(0, |s| crate::write::session_fingerprint(&s.token));
            return crate::export::export(
                &app.geometry.barrier,
                &app.export,
                app.config.db_path.clone(),
                app.writer.as_ref().map(|w| w.conn.clone()),
                &key,
                session,
                app.clock.monotonic(),
                now,
            )
            .await;
        }
        if let Some(id) = companion_id {
            return crate::download::companion(
                app.config.db_path.clone(),
                app.config.roots.clone(),
                app.config.companion_max_bytes,
                id,
                &headers,
                app.downloads.clone(),
                &app.geometry.barrier,
            )
            .await;
        }
        if let Some(id) = stl_id {
            // Only `plate=<number>` and `format=ascii|binary` are understood; anything else is refused rather than ignored.
            let (plate, format) = match stl_query(uri_query.as_deref()) {
                Ok(parsed) => parsed,
                Err(()) => return error_coded(400, ErrorCode::ReqInvalidArguments, &[]),
            };
            return crate::download::stl(
                &app.geometry,
                app.config.db_path.clone(),
                app.config.roots.clone(),
                id,
                plate,
                format,
            )
            .await;
        }
        let id = download_id.unwrap();
        return crate::download::download(
            app.config.db_path.clone(),
            app.config.roots.clone(),
            id,
            &headers,
            app.downloads.clone(),
            &app.geometry.barrier,
        )
        .await;
    }
    if method == Method::GET {
        let must_change = current.is_some()
            && app
                .data
                .lock()
                .unwrap()
                .auth
                .as_ref()
                .is_some_and(|a| a.must_change);
        return match path.as_str() {
            "/api/health"=>Json(json!({"ok":true})).into_response(),
            "/api/session"=>Json(json!({"authenticated":app.config.allow_no_auth || current.is_some(),"mustChangePassword":must_change,"writable":app.config.write && current.is_some() && !must_change,"fileOps":fileops::capability(&app) && current.is_some() && !must_change,"uploadable":app.uploads.is_some() && current.is_some() && !must_change,"slicerLinks":app.slicer.is_some() && (app.config.allow_no_auth || current.is_some()) && !must_change,"companionMaxBytes":app.config.companion_max_bytes,"csrfToken":current.as_ref().map(|s|&s.csrf),"deleteConfirmed":current.as_ref().is_some_and(|s|s.delete_confirmed)})).into_response(),
            "/"=>([(header::CONTENT_TYPE,"text/html; charset=utf-8")],include_str!("../static/index.html")).into_response(),
            "/static/app.js"=>([(header::CONTENT_TYPE,"application/javascript; charset=utf-8")],include_str!("../static/app.js")).into_response(),
            "/static/app.css"=>([(header::CONTENT_TYPE,"text/css; charset=utf-8")],include_str!("../static/app.css")).into_response(),
            p if p=="/api/login" || p=="/api/logout" || p=="/api/password" || p.starts_with("/api/invoke/")=>error_coded(405, ErrorCode::WebMethodNotAllowed, &[]),
            _=>error_coded(404, ErrorCode::WebNotFound, &[])
        };
    }
    if matches!(
        path.as_str(),
        "/" | "/api/health" | "/api/session" | "/static/app.js" | "/static/app.css"
    ) {
        return error_coded(405, ErrorCode::WebMethodNotAllowed, &[]);
    }
    if path != "/api/login" && !app.config.allow_no_auth {
        let Some(s) = &current else {
            return error_coded(401, ErrorCode::WebLoginRequired, &[]);
        };
        let token = headers
            .get("x-csrf-token")
            .map(|h| h.as_bytes())
            .unwrap_or_default();
        if !bool::from(token.ct_eq(s.csrf.as_bytes())) {
            return error_coded(403, ErrorCode::WebCsrfInvalid, &[]);
        }
    }
    if path == crate::ui_crash::ROUTE { return ui_crash(&app, current.as_ref(), &peer, &headers, req.into_body(), now).await; }
    if path == restore::ROUTE {
        if method != Method::POST {
            return error_coded(405, ErrorCode::WebMethodNotAllowed, &[]);
        }
        return restore::handle(app, current, peer, req).await;
    }
    if restore {
        return restore_upload::handle(app, current, peer, req).await;
    }
    if path == "/api/upload" {
        return uploads::upload(app, current.unwrap(), req).await;
    }
    if path == COMPANION_UPLOAD {
        return companion_upload(app, current.expect("authenticated fileops"), req).await;
    }
    if path == "/api/logout" {
        if let Err(e) = read_body(req.into_body()).await {
            return *e;
        }
        let _change = app.changes.lock().await;
        if let Some(s) = current {
            revoke_session(&mut app.data.lock().unwrap(), &s.token);
        }
        return with_cookie(
            Json(json!({"ok":true})).into_response(),
            "",
            is_secure,
            true,
        );
    }
    if path.starts_with("/api/invoke/")
        && !app.config.allow_no_auth
        && app
            .data
            .lock()
            .unwrap()
            .auth
            .as_ref()
            .is_some_and(|a| a.must_change)
    {
        return password_change_required();
    }
    if !headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            let mime = v.split(';').next().unwrap_or("").trim();
            mime == "application/json"
                || (mime.starts_with("application/") && mime.ends_with("+json"))
        })
    {
        return error_coded(400, ErrorCode::ReqInvalidArguments, &[]);
    }
    // Uploads and file operations carry their own operation journal, so the
    // request id only applies to plain catalog writes. Format errors surface
    // before any work is admitted.
    let idempotent = is_write
        && !uploads::command(command)
        && (!crate::write::FILE_OPS_COMMANDS.contains(&command)
            || crate::write::companion_edit_command(command));
    let request_id = if idempotent {
        let mut values = headers.get_all(crate::idempotency::HEADER).iter();
        match (values.next(), values.next()) {
            (None, _) => None,
            (Some(v), None) => match v.to_str().ok().filter(|s| crate::idempotency::valid_key(s)) {
                Some(s) => Some(s.to_owned()),
                None => return fileops::failure(400, "request_id_invalid"),
            },
            _ => return fileops::failure(400, "request_id_invalid"),
        }
    } else {
        None
    };
    // Reserve before buffering, including for chunked uploads. RAII releases the
    // place on invalid input, timeout or cancellation, then hands it to the worker.
    let admission = if is_write && !uploads::command(command) {
        match admit_write(&app, current.as_ref().expect("authenticated write")) {
            Ok(permit) => Some(permit),
            Err(response) => return *response,
        }
    } else {
        None
    };
    let seconds = if crate::write::image_command(command) {
        30
    } else {
        15
    };
    let args = match json_body(req.into_body(), body_limit(command), seconds).await {
        Ok(v) => v,
        Err(e) => return *e,
    };
    match path.as_str() {
        "/api/login" => {
            match tokio::spawn(login(app.clone(), peer.clone(), now, is_secure, args)).await {
                Ok(r) => r,
                Err(_) => error_coded(500, ErrorCode::WebServerInternal, &[]),
            }
        }
        "/api/password" => {
            let guard = match app.changes.clone().try_lock_owned() {
                Ok(g) => g,
                Err(_) => return error_coded(503, ErrorCode::WebPasswordChangeActive, &[]),
            };
            match tokio::spawn(change_password(
                app.clone(),
                peer.clone(),
                now,
                is_secure,
                current,
                args,
                guard,
            ))
            .await
            {
                Ok(r) => r,
                Err(_) => error_coded(500, ErrorCode::WebServerInternal, &[]),
            }
        }
        p if p.starts_with("/api/invoke/") => {
            if !is_write && printer_service::command(command) {
                // Each call makes the server contact a stored printer, so only sessions that may
                // change the catalog trigger it; everyone else gets no printer traffic at all.
                if command == "get_printer_job_thumbnail" && !(app.config.write && current.is_some()) {
                    return error_coded(403, ErrorCode::WebCommandUnavailable, &[]);
                }
                return printer_service::read(app, command.to_owned(), args).await;
            }
            if uploads::command(command) {
                let command = command.to_owned();
                return tokio::spawn(async move {
                    uploads::invoke(app, current.unwrap(), &command, args).await
                })
                .await
                .unwrap_or_else(|_| error(500, "import_internal"));
            }
            if crate::write::FILE_OPS_COMMANDS.contains(&command) {
                if let (true, Some(request_id)) = (
                    crate::write::companion_edit_command(command),
                    request_id.clone(),
                ) {
                    return idempotent_fileop(
                        app,
                        current.expect("authenticated fileops"),
                        peer.clone(),
                        command.to_owned(),
                        args,
                        audit.expect("fileops audit"),
                        admission.unwrap(),
                        request_id,
                    )
                    .await;
                }
                return fileops::invoke(
                    app,
                    current.expect("authenticated fileops"),
                    peer.clone(),
                    command.to_owned(),
                    args,
                    admission.unwrap(),
                    audit.expect("fileops audit"),
                )
                .await;
            }
            if is_write {
                let current = current.expect("authenticated write");
                if let Some(request_id) = request_id {
                    return idempotent_write(
                        app,
                        current,
                        peer.clone(),
                        command.to_owned(),
                        args,
                        audit,
                        admission,
                        request_id,
                    )
                    .await;
                }
                return write_invoke(
                    app,
                    current,
                    peer.clone(),
                    command.to_owned(),
                    args,
                    audit,
                    admission.unwrap(),
                    None,
                )
                .await;
            }
            if command == crate::slicer::COMMAND {
                // Hashed so the raw session token never sits in another table.
                let key = current.as_ref().map_or_else(
                    || format!("p{peer}"),
                    |s| format!("s{}", crate::idempotency::session_key(&s.token)),
                );
                return crate::slicer::mint(
                    app.slicer.as_ref().expect("checked above"),
                    crate::slicer::Catalog {
                        barrier: app.geometry.barrier.clone(),
                        db_path: app.config.db_path.clone(),
                        roots: app.config.roots.clone(),
                    },
                    &key,
                    now,
                    &args,
                )
                .await;
            }
            // The removed-files part of the companion list belongs to file management only.
            let mut args = args;
            if command == "list_companions" && !(app.config.file_ops && app.config.write) {
                if let Some(object) = args.as_object_mut() {
                    object.remove("includeRemoved");
                }
            }
            if command == "list_folders" {
                if let Some(response) = fileops::list_folders(&app).await {
                    return response;
                }
            }
            if crate::source_dirs::READ.contains(&command) {
                return crate::source_dirs::invoke(
                    app.config.db_path.clone(),
                    app.config.source_roots.clone(),
                    command.to_owned(),
                    args,
                    app.geometry.clone(),
                )
                .await;
            }
            // The comparison and the issue scan number their roots like the preview does: the file roots only,
            // not the desktop trash folder `roots` carries for downloads.
            let report_roots = if matches!(command, "disk_sync_report" | "scan_catalog_issues") {
                &app.config.file_roots
            } else {
                &app.config.roots
            };
            invoke(
                app.config.db_path.clone(),
                report_roots.clone(),
                p[12..].into(),
                args,
                app.geometry.clone(),
            )
            .await
        }
        _ => error_coded(404, ErrorCode::WebNotFound, &[]),
    }
}
struct LoginAttempt {
    app: Arc<App>,
    peer: String,
    existing: bool,
}
impl Drop for LoginAttempt {
    fn drop(&mut self) {
        self.app
            .data
            .lock()
            .unwrap()
            .limits
            .release(&self.peer, self.existing);
    }
}
async fn verify_client(
    app: Arc<App>,
    peer: &str,
    hash: String,
    value: String,
    existing: bool,
) -> Result<bool, Box<Response>> {
    {
        let mut d = app.data.lock().unwrap();
        d.limits
            .reserve(peer, app.clock.now(), existing)
            .map_err(|t| {
                event("Sperre", peer, app.clock.now());
                Box::new(retry_response(t))
            })?;
    }
    let _attempt = LoginAttempt {
        app: app.clone(),
        peer: peer.into(),
        existing,
    };
    let permit = password::hash_slot()
        .await
        .map_err(|_| boxed_coded(503, ErrorCode::WebPasswordCheckBusy, &[]))?;
    {
        let d = app.data.lock().unwrap();
        // Recheck after waiting for a hash slot. Own reservation already counts
        // toward the per-client and global budgets; do not reserve it twice.
        if let Some(f) = d.limits.clients.get(peer) {
            let now = app.clock.now();
            if f.until > now {
                return Err(Box::new(retry_response(f.until - now)));
            }
        }
    }
    let valid = password::verify_with_slot(hash, value, permit)
        .await
        .map_err(|_| boxed_coded(503, ErrorCode::WebPasswordCheckBusy, &[]))?;
    if !valid {
        let now = app.clock.now();
        app.data.lock().unwrap().limits.failure(peer, now);
        event("Fehlschlag", peer, now);
    }
    Ok(valid)
}
async fn login(app: Arc<App>, peer: String, now: u64, secure: bool, args: Value) -> Response {
    if app.config.allow_no_auth {
        return Json(json!({"ok":true,"mustChangePassword":false,"writable":false,"fileOps":false,"slicerLinks":app.slicer.is_some(),"csrfToken":null}))
            .into_response();
    }
    let password = match string(&args, "password") {
        Ok(s) => s.to_owned(),
        Err(e) => return *e,
    };
    let (hash, revision) = {
        let d = app.data.lock().unwrap();
        (d.auth.as_ref().unwrap().password_hash.clone(), d.revision)
    };
    let valid = match verify_client(app.clone(), &peer, hash, password, false).await {
        Ok(v) => v,
        Err(e) => return *e,
    };
    let _change = app.changes.lock().await;
    let mut d = app.data.lock().unwrap();
    if !valid || revision != d.revision {
        return error_coded(401, ErrorCode::WebPasswordIncorrect, &[]);
    }
    d.limits.success(&peer);
    event("Erfolg", &peer, now);
    let s = match new_session(&mut d, &peer, now) {
        Ok(s) => s,
        Err(e) => return *e,
    };
    with_cookie(Json(json!({"ok":true,"mustChangePassword":d.auth.as_ref().unwrap().must_change,"writable":app.config.write && !d.auth.as_ref().unwrap().must_change,"fileOps":fileops::capability(&app) && !d.auth.as_ref().unwrap().must_change,"uploadable":app.uploads.is_some() && !d.auth.as_ref().unwrap().must_change,"slicerLinks":app.slicer.is_some() && !d.auth.as_ref().unwrap().must_change,"companionMaxBytes":app.config.companion_max_bytes,"csrfToken":s.csrf})).into_response(),&s.token,secure,false)
}
async fn change_password(
    app: Arc<App>,
    peer: String,
    now: u64,
    secure: bool,
    current: Option<Session>,
    args: Value,
    _guard: tokio::sync::OwnedMutexGuard<()>,
) -> Response {
    let Some(current) = current else {
        return error_coded(401, ErrorCode::WebLoginRequired, &[]);
    };
    let old = match string(&args, "current") {
        Ok(s) => s.to_owned(),
        Err(e) => return *e,
    };
    let new = match string(&args, "new") {
        Ok(s) => s.to_owned(),
        Err(e) => return *e,
    };
    let hash = {
        let d = app.data.lock().unwrap();
        if !d.sessions.contains_key(&current.token) {
            return error_coded(401, ErrorCode::WebLoginRequired, &[]);
        }
        d.auth.as_ref().unwrap().password_hash.clone()
    };
    match verify_client(app.clone(), &peer, hash, old.clone(), true).await {
        Ok(true) => {}
        Ok(false) => {
            return error_coded(401, ErrorCode::WebCurrentPasswordIncorrect, &[]);
        }
        Err(e) => return *e,
    }
    if let Err(violation) = password::check_policy(&new, Some(&old)) {
        return error_coded(422, violation.code(), &violation.params());
    }
    let hash = match password::hash_password(new).await {
        Ok(h) => h,
        Err(_) => return error_coded(503, ErrorCode::WebPasswordCheckBusy, &[]),
    };
    let auth = AuthFile {
        version: 1,
        password_hash: hash,
        must_change: false,
        updated_at: now,
    };
    let token = match random_token() {
        Ok(s) => s,
        Err(e) => return *e,
    };
    let csrf = match random_token() {
        Ok(s) => s,
        Err(e) => return *e,
    };
    // The async change guard serializes login/logout with publication without
    // holding the in-memory mutex during filesystem I/O.
    {
        let mut d = app.data.lock().unwrap();
        cleanup(&mut d, app.clock.now());
        if !d.sessions.contains_key(&current.token) {
            return error_coded(401, ErrorCode::WebLoginRequired, &[]);
        }
    }
    let path = app.config.auth_file.clone();
    let persisted = auth.clone();
    if !matches!(
        tokio::task::spawn_blocking(move || password::write_auth(&path, &persisted)).await,
        Ok(Ok(()))
    ) {
        return error_coded(500, ErrorCode::WebServerInternal, &[]);
    }
    let now = app.clock.now();
    let mut d = app.data.lock().unwrap();
    cleanup(&mut d, now);
    let active = d.sessions.contains_key(&current.token);
    d.auth = Some(auth);
    d.revision += 1;
    // Links handed out under the old password stop working with it.
    if let Some(slicer) = &app.slicer {
        slicer.rotate();
    }
    for session in d.sessions.values() {
        session.validity.revoke();
    }
    d.sessions.clear();
    d.limits.success(&peer);
    event("Passwortänderung", &peer, now);
    if !active {
        return error_coded(401, ErrorCode::WebSessionExpired, &[]);
    }
    d.sessions.insert(
        token.clone(),
        Session {
            token: token.clone(),
            validity: SessionValidity::new(now),
            csrf: csrf.clone(),
            client: peer,
            created: now,
            seen: now,
            bucket: crate::write::Bucket::new(now),
            printer_tests: VecDeque::new(),
            delete_confirmed: false,
        },
    );
    with_cookie(
        Json(json!({"ok":true,"mustChangePassword":false,"writable":app.config.write,"fileOps":fileops::capability(&app),"uploadable":app.uploads.is_some(),"slicerLinks":app.slicer.is_some(),"companionMaxBytes":app.config.companion_max_bytes,"csrfToken":csrf})).into_response(),
        &token,
        secure,
        false,
    )
}

#[cfg(test)]
#[path = "web_security_tests.rs"]
mod security_tests;

async fn ui_crash(app: &App, current: Option<&Session>, peer: &str, headers: &HeaderMap, body: Body, now: u64) -> Response {
    let json = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(';').next().unwrap_or("").trim() == "application/json");
    if !json { return error_coded(400, ErrorCode::ReqInvalidArguments, &[]); }
    let key = current.map_or_else(|| format!("p{peer}"), |s| format!("s{}", crate::idempotency::session_key(&s.token)));
    let allowed = {
        let mut data = app.data.lock().unwrap();
        let reports = &mut data.limits.crash_reports;
        reports.retain(|_, t| t.back().is_some_and(|last| now.saturating_sub(*last) < crate::ui_crash::WINDOW_SECONDS));
        (reports.contains_key(&key) || reports.len() < crate::ui_crash::MAX_SENDERS) && crate::ui_crash::allow(reports.entry(key).or_default(), now)
    };
    if !allowed {
        let mut r = error_coded(429, ErrorCode::WebTooManyRequests, &[]);
        r.headers_mut().insert("retry-after", crate::ui_crash::WINDOW_SECONDS.to_string().parse().unwrap());
        return r;
    }
    let value = match json_body(body, crate::ui_crash::MAX_BODY, 5).await { Ok(v) => v, Err(e) => return *e };
    match crate::ui_crash::line(&value) {
        Some(line) => { eprintln!("{line}"); StatusCode::NO_CONTENT.into_response() }
        None => error_coded(400, ErrorCode::ReqInvalidArguments, &[]),
    }
}

fn admit_write(app: &App, current: &Session) -> Result<tokio::sync::OwnedSemaphorePermit, Box<Response>> {
    let gate = app.writer.as_ref().expect("write connection initialized");
    {
        let mut data = app.data.lock().unwrap();
        cleanup(&mut data, app.clock.now());
        let Some(session) = data.sessions.get_mut(&current.token) else {
            return Err(boxed_coded(401, ErrorCode::WebSessionExpired, &[]));
        };
        if !session.bucket.take(app.clock.now()) {
            return Err(Box::new(crate::write::retry(429)));
        }
    }
    gate.admission
        .clone()
        .try_acquire_owned()
        .map_err(|_| Box::new(crate::write::retry(503)))
}
const COMPANION_UPLOAD: &str = "/api/companion-upload";

/// Strict percent-decoding of the file name header (the browser sends `encodeURIComponent`).
fn decode_upload_name(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let h = (*bytes.get(i + 1)? as char).to_digit(16)?;
            let l = (*bytes.get(i + 2)? as char).to_digit(16)?;
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `POST /api/companion-upload`: one companion file as a raw body (`Content-Length`
/// required), the model in `X-File-Id`, the name percent-encoded in `X-Upload-Name`.
/// Everything that can be judged from the headers is refused before a byte is read.
async fn companion_upload(app: Arc<App>, current: Session, req: Request) -> Response {
    if req.method() != Method::POST {
        return error_coded(405, ErrorCode::WebMethodNotAllowed, &[]);
    }
    if app
        .data
        .lock()
        .unwrap()
        .auth
        .as_ref()
        .is_some_and(|a| a.must_change)
    {
        return password_change_required();
    }
    let headers = req.headers().clone();
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        != Some("application/octet-stream")
    {
        return fileops::failure(400, "content_type");
    }
    let Some(length) = headers.get(header::CONTENT_LENGTH) else {
        return fileops::failure(411, "length_required");
    };
    let Some(length) = length
        .to_str()
        .ok()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return fileops::failure(400, "length_invalid");
    };
    let Some(file_id) = headers
        .get("x-file-id")
        .and_then(|h| h.to_str().ok())
        .filter(|s| !s.is_empty() && s.len() < 19 && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|id| *id > 0)
    else {
        return fileops::failure(400, "invalid_arguments");
    };
    let Some(name) = headers
        .get("x-upload-name")
        .and_then(|h| h.to_str().ok())
        .filter(|s| s.len() <= 3072)
        .and_then(decode_upload_name)
    else {
        return fileops::failure(400, "name_invalid");
    };
    if let Err(e) =
        katalog_core::fsops::prepare_companion_name(&name, length, app.config.companion_max_bytes)
    {
        return *fileops::core_error(e);
    }
    let mut ids = headers.get_all(crate::idempotency::HEADER).iter();
    let request_id = match (ids.next(), ids.next()) {
        (None, _) => None,
        (Some(v), None) => match v.to_str().ok().filter(|s| crate::idempotency::valid_key(s)) {
            Some(s) => Some(s.to_owned()),
            None => return fileops::failure(400, "request_id_invalid"),
        },
        _ => return fileops::failure(400, "request_id_invalid"),
    };
    let audit = req
        .extensions()
        .get::<Arc<WriteProgress>>()
        .cloned()
        .expect("companion upload audit");
    let admission = match admit_write(&app, &current) {
        Ok(permit) => permit,
        Err(response) => return *response,
    };
    let body = req.into_body();
    let Some(request_id) = request_id else {
        return fileops::add_companion(
            app,
            current,
            file_id,
            name,
            length,
            body,
            audit,
            admission,
            fileops::COMPANION_IDLE,
        )
        .await;
    };
    // The client sends a fresh request id for every attempt (a chosen file is one attempt), so the
    // key only recognises a network-level resend of the very same request. Hashing the content
    // would mean reading the whole body twice, so file, name and length stand in for it.
    let args_hash =
        crate::idempotency::args_hash(&json!({"fileId": file_id, "name": name, "length": length}));
    let (app2, current2, audit2) = (app.clone(), current.clone(), audit.clone());
    run_once(
        &app,
        &current,
        &request_id,
        crate::write::ROUTE_WRITES[0],
        args_hash,
        &Some(audit),
        Some(admission),
        move |guard, permit| async move {
            let clock = app2.clock.clone();
            let work = tokio::spawn(fileops::add_companion(
                app2,
                current2,
                file_id,
                name,
                length,
                body,
                audit2,
                permit,
                fileops::COMPANION_IDLE,
            ));
            record_outcome(guard, work, clock).await
        },
    )
    .await
}
/// Runs a write at most once per (session, request id). A repeat of a finished
/// request is answered from the stored result; a repeat of a running one waits
/// for it, so a client retry after a timeout never applies the change twice.
/// `work` receives the guard that records the outcome and the admission place.
#[allow(clippy::too_many_arguments)]
async fn run_once<F, Fut>(
    app: &Arc<App>,
    current: &Session,
    request_id: &str,
    name: &'static str,
    args_hash: u64,
    audit: &Option<Arc<WriteProgress>>,
    mut admission: Option<tokio::sync::OwnedSemaphorePermit>,
    work: F,
) -> Response
where
    F: FnOnce(crate::idempotency::Guard, tokio::sync::OwnedSemaphorePermit) -> Fut,
    Fut: std::future::Future<Output = Response>,
{
    use crate::idempotency::{self, Begin};
    let store = app
        .writer
        .as_ref()
        .expect("write connection initialized")
        .idem
        .clone();
    let session = idempotency::session_key(&current.token);
    loop {
        match store.begin(session, request_id, name, args_hash, app.clock.monotonic()) {
            Begin::Run(guard) => {
                let permit = match admission.take() {
                    Some(p) => p,
                    None => match admit_write(app, current) {
                        Ok(p) => p,
                        Err(r) => return *r,
                    },
                };
                return work(guard, permit).await;
            }
            Begin::Wait(mut finished) => {
                // Do not hold an admission place while another request does the work.
                admission = None;
                let _ = finished.changed().await;
            }
            Begin::Replay(stored) => {
                if let Some(audit) = audit {
                    audit
                        .replay
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                return stored
                    .to_response()
                    .unwrap_or_else(|| fileops::failure(409, "request_id_result_unavailable"));
            }
            Begin::Reused => return fileops::failure(422, "request_id_reused"),
            Begin::Full => return crate::write::retry(503),
        }
    }
}
#[allow(clippy::too_many_arguments)]
async fn idempotent_write(
    app: Arc<App>,
    current: Session,
    peer: String,
    command: String,
    args: Value,
    audit: Option<Arc<WriteProgress>>,
    admission: Option<tokio::sync::OwnedSemaphorePermit>,
    request_id: String,
) -> Response {
    let args_hash = crate::idempotency::args_hash(&args);
    let name = WRITE_COMMANDS
        .iter()
        .copied()
        .find(|c| *c == command)
        .expect("allowlisted write");
    let (app2, current2, audit2) = (app.clone(), current.clone(), audit.clone());
    run_once(
        &app,
        &current,
        &request_id,
        name,
        args_hash,
        &audit,
        admission,
        move |guard, permit| {
            write_invoke(
                app2,
                current2,
                peer,
                command,
                args,
                audit2,
                permit,
                Some(guard),
            )
        },
    )
    .await
}
/// The same guarantee for a file operation that runs in its own task: the outcome is
/// recorded even when the HTTP request is dropped before the operation ends.
#[allow(clippy::too_many_arguments)]
async fn idempotent_fileop(
    app: Arc<App>,
    current: Session,
    peer: String,
    command: String,
    args: Value,
    audit: Arc<WriteProgress>,
    admission: tokio::sync::OwnedSemaphorePermit,
    request_id: String,
) -> Response {
    let args_hash = crate::idempotency::args_hash(&args);
    let name = WRITE_COMMANDS
        .iter()
        .copied()
        .find(|c| *c == command)
        .expect("allowlisted write");
    let (app2, current2, audit2) = (app.clone(), current.clone(), Some(audit.clone()));
    run_once(
        &app,
        &current,
        &request_id,
        name,
        args_hash,
        &audit2.clone(),
        Some(admission),
        move |guard, permit| async move {
            let clock = app2.clock.clone();
            let work = tokio::spawn(fileops::invoke(
                app2, current2, peer, command, args, permit, audit,
            ));
            record_outcome(guard, work, clock).await
        },
    )
    .await
}
/// Records the finished answer under the request id from a detached task, so a retry
/// finds it even if the HTTP future was dropped by the request timeout.
async fn record_outcome(
    guard: crate::idempotency::Guard,
    work: tokio::task::JoinHandle<Response>,
    clock: Arc<dyn Clock>,
) -> Response {
    let (reply, delivered) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let response = work
            .await
            .unwrap_or_else(|_| error_coded(500, ErrorCode::WebServerInternal, &[]));
        let (parts, body) = response.into_parts();
        let response = match axum::body::to_bytes(body, usize::MAX).await {
            Ok(bytes) => {
                guard.finish(
                    parts.status.as_u16(),
                    parts.headers.get(header::CONTENT_TYPE).cloned(),
                    bytes.clone(),
                    clock.monotonic(),
                );
                Response::from_parts(parts, Body::from(bytes))
            }
            Err(_) => error_coded(500, ErrorCode::WebServerInternal, &[]),
        };
        let _ = reply.send(response);
    });
    delivered
        .await
        .unwrap_or_else(|_| error_coded(500, ErrorCode::WebServerInternal, &[]))
}
#[allow(clippy::too_many_arguments)]
async fn write_invoke(
    app: Arc<App>,
    current: Session,
    peer: String,
    command: String,
    mut args: Value,
    audit: Option<Arc<WriteProgress>>,
    admission: tokio::sync::OwnedSemaphorePermit,
    replay: Option<crate::idempotency::Guard>,
) -> Response {
    // Removing many catalog entries at once needs the password (see `fileops::REMOVAL_PASSWORD_FROM`).
    // A password that is sent is always checked here, before any budget or backup, and taken out of
    // the arguments so that the strict argument check of the command never sees it.
    let mut verified = false;
    if command == "remove_files_from_catalog" {
        if let Some(password) = args.as_object_mut().and_then(|o| o.remove("password")) {
            let Value::String(password) = password else {
                return fileops::failure(400, "invalid_arguments");
            };
            let hash = app
                .data
                .lock()
                .unwrap()
                .auth
                .as_ref()
                .map(|a| a.password_hash.clone());
            let Some(hash) = hash else {
                return fileops::failure(403, "password_invalid");
            };
            match verify_client(app.clone(), &peer, hash, password, true).await {
                Ok(true) => verified = true,
                Ok(false) => return fileops::failure(403, "password_invalid"),
                Err(r) => return *r,
            }
        }
    }
    let catalog_guard = match app.geometry.barrier.writer() {
        Ok(g) => g,
        Err(_) => return crate::barrier::maintenance(),
    };
    let gate = app.writer.as_ref().expect("write connection initialized");
    let started = std::time::Instant::now();
    let clock = app.clock.clone();
    // A rescan parses a file before it needs the write connection, so it takes the single
    // scan place first and only later the write place; all other writes take the latter at once.
    let rescan = command == "rescan_file_metadata";
    let (worker, scan_permit) = if rescan {
        let Ok(Ok(scan)) = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            gate.rescan.clone().acquire_owned(),
        )
        .await
        else {
            return crate::write::retry(503);
        };
        (None, Some(scan))
    } else {
        let Ok(Ok(worker)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            gate.worker.clone().acquire_owned(),
        )
        .await
        else {
            return crate::write::retry(503);
        };
        (Some(worker), None)
    };
    // Permits live with blocking work, including after HTTP timeout/disconnect.
    let exec_ctx = crate::write::ExecContext {
        source_roots: app.config.source_roots.clone(),
        db_path: app.config.db_path.clone(),
        roots: app.config.roots.clone(),
        limits: app
            .config
            .upload
            .as_ref()
            .map(|u| u.limits)
            .unwrap_or_default(),
        step: app.geometry.step.clone(),
    };
    let work = tokio::task::spawn_blocking(move || {
        let _catalog_guard = catalog_guard;
        let (_admission, _scan) = (admission, scan_permit);
        let mut worker = worker;
        // The five seconds for the write place and the database lock count from when the request
        // is ready for them: a rescan may spend most of its budget reading the file first (a STEP
        // file in the worker takes up to half a minute).
        let mut lock_from = started;
        let prepared = if rescan {
            let prepared = match crate::write::prepare_rescan(&args, &exec_ctx) {
                Ok(p) => p,
                Err(response) => return *response,
            };
            // Write place and lock then share five seconds, as for every other write.
            lock_from = std::time::Instant::now();
            let deadline = lock_from + std::time::Duration::from_secs(5);
            loop {
                if app.geometry.barrier.snapshot().state != crate::barrier::State::Open {
                    return crate::barrier::maintenance();
                }
                match app
                    .writer
                    .as_ref()
                    .unwrap()
                    .worker
                    .clone()
                    .try_acquire_owned()
                {
                    Ok(permit) => {
                        worker = Some(permit);
                        break;
                    }
                    Err(_) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(5))
                    }
                    Err(_) => return crate::write::retry(503),
                }
            }
            Some(prepared)
        } else {
            None
        };
        let _worker = worker;
        let removal_ids = if command == "remove_files_from_catalog" {
            match crate::write::removal_ids(&args) {
                Ok(ids) => Some(ids),
                Err(response) => return *response,
            }
        } else {
            None
        };
        if let (Some(ids), Some(progress)) = (&removal_ids, &audit) {
            progress.set_file_ids(ids);
        }
        // Share the import admission permit through commit and journal persistence.
        // No import can begin in the gap between the idle check and the DELETE.
        let _import_permit = if removal_ids.is_some() {
            if let Some(rt) = &app.uploads {
                let Ok(permit) = rt.active.clone().try_acquire_owned() else {
                    return crate::write::retry(503);
                };
                match rt.store.has_importing() {
                    Ok(false) => Some(permit),
                    Ok(true) => return crate::write::retry(503),
                    Err(_) => return error_coded(500, ErrorCode::WebServerInternal, &[]),
                }
            } else {
                None
            }
        } else {
            None
        };
        // 6d participates in the same exclusive filesystem/DB-removal region.
        let _fileops = if removal_ids.is_some() {
            if let Some(rt) = &app.fileops {
                match rt.state.try_lock() {
                    Ok(g) => Some(g),
                    Err(std::sync::TryLockError::WouldBlock) => return crate::write::retry(503),
                    Err(std::sync::TryLockError::Poisoned(_)) => {
                        return fileops::failure(503, "restart_required")
                    }
                }
            } else {
                None
            }
        } else {
            None
        };
        if printer_service::command(&command) {
            if !uploads::authenticated(&app, &current) {
                return error_coded(401, ErrorCode::WebSessionExpired, &[]);
            }
            if command == "test_printer_connection" {
                let allowed = app
                    .data
                    .lock()
                    .unwrap()
                    .sessions
                    .get_mut(&current.token)
                    .is_some_and(|s| {
                        printer_service::allow_test(&mut s.printer_tests, app.clock.now())
                    });
                if !allowed {
                    let mut r = error_coded(429, ErrorCode::WebTooManyRequests, &[]);
                    r.headers_mut().insert(
                        "retry-after",
                        printer_service::TEST_WINDOW_SECONDS
                            .to_string()
                            .parse()
                            .unwrap(),
                    );
                    return r;
                }
            }
            return printer_service::execute(&app, &command, &args);
        }
        let mutex = &app.writer.as_ref().unwrap().conn;
        let deadline = lock_from + std::time::Duration::from_secs(5);
        let locked = loop {
            if std::time::Instant::now() >= deadline {
                return crate::write::retry(503);
            }
            match mutex.try_lock() {
                Err(std::sync::TryLockError::WouldBlock)
                    if std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(5))
                }
                Err(std::sync::TryLockError::WouldBlock) => return crate::write::retry(503),
                Err(std::sync::TryLockError::Poisoned(e)) => break Err(e),
                Ok(c) => break Ok(c),
            }
        };
        let mut conn = match locked {
            Ok(conn) => conn,
            Err(poisoned) => {
                if removal_ids.is_some() {
                    return fileops::failure(503, "restart_required");
                }
                let conn = poisoned.into_inner();
                if !conn.is_autocommit() && conn.execute_batch("ROLLBACK").is_err() {
                    eprintln!("write error_kind=poison_rollback");
                    return error_coded(500, ErrorCode::WebServerInternal, &[]);
                }
                if !conn.is_autocommit() {
                    eprintln!("write error_kind=poison_transaction_state");
                    return error_coded(500, ErrorCode::WebServerInternal, &[]);
                }
                mutex.clear_poison();
                conn
            }
        };
        {
            let mut data = app.data.lock().unwrap();
            cleanup(&mut data, app.clock.now());
            if !data.sessions.contains_key(&current.token) {
                return error_coded(401, ErrorCode::WebSessionExpired, &[]);
            }
            if data.auth.as_ref().is_none_or(|a| a.must_change) {
                return error_coded(403, ErrorCode::WebPasswordChangeRequired, &[]);
            }
        }
        if let Some(ids) = &removal_ids {
            let mut active_count = 0;
            for id in ids {
                match conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM files WHERE id=?1 AND deleted_at IS NULL)",
                    [id],
                    |r| r.get::<_, bool>(0),
                ) {
                    Ok(true) => active_count += 1,
                    Ok(false) => (),
                    Err(_) => return fileops::failure(500, "internal"),
                }
            }
            // Before budget and backup: a large removal only with the verified password.
            if active_count >= fileops::REMOVAL_PASSWORD_FROM && !verified {
                return fileops::failure(403, "password_required");
            }
            let mut safety = match app.fileops_safety.lock() {
                Ok(s) => s,
                Err(_) => return fileops::failure(503, "restart_required"),
            };
            if let Err(e) = safety.reserve(
                crate::fileops_safety::DestructiveKind::Permanent,
                active_count,
                app.clock.now(),
            ) {
                return *fileops::budget_error(e);
            }
            if safety
                .ensure_backups(
                    &conn,
                    &app.config.db_path,
                    active_count,
                    true,
                    app.clock.now(),
                )
                .is_err()
            {
                return fileops::failure(503, "backup_failed");
            }
            drop(safety);
            // Password change/logout remain responsive; check again after backup.
            let mut data = app.data.lock().unwrap();
            cleanup(&mut data, app.clock.now());
            if !data.sessions.contains_key(&current.token) {
                return fileops::failure(401, "session_expired");
            }
            drop(data);
            if let Some(progress) = &audit {
                progress.set_file_ids(ids);
            }
        }
        let execution = if removal_ids.is_some() {
            let cancel = fileops::operation_cancellation(&app, &current);
            let result = cancel.run(&mut conn, |c| {
                crate::write::execute(c, &command, &args, &exec_ctx)
            });
            if cancel.interrupted() {
                return fileops::failure(409, "not_started");
            }
            match result {
                Ok(result) => result,
                Err(()) => return fileops::failure(500, "internal"),
            }
        } else if let Some(prepared) = prepared {
            crate::write::apply_rescan(&mut conn, prepared)
        } else {
            crate::write::execute(&mut conn, &command, &args, &exec_ctx)
        };
        match execution {
            Ok((response, changes)) => {
                drop(conn);
                if let (Some(ids), Some(rt)) = (&removal_ids, &app.uploads) {
                    if rt.store.reset_removed(ids).is_err() {
                        // The catalog commit is final; startup reconciliation repairs the journal.
                        rt.store.require_restart();
                        eprintln!("write error_kind=journal_restart_required");
                    }
                    rt.changed_blocking();
                }
                if let Some(audit) = audit {
                    audit
                        .changes
                        .store(changes, std::sync::atomic::Ordering::Relaxed);
                }
                response
            }
            Err(response) => *response,
        }
    });
    let Some(guard) = replay else {
        return work
            .await
            .unwrap_or_else(|_| error_coded(500, ErrorCode::WebServerInternal, &[]));
    };
    record_outcome(guard, work, clock).await
}

#[cfg(test)]
#[path = "ui_crash_tests.rs"]
mod ui_crash_tests;

#[cfg(test)]
#[path = "write_tests.rs"]
mod write_tests;

#[cfg(test)]
#[path = "upload_http_tests.rs"]
mod upload_http_tests;

#[cfg(test)]
#[path = "fileops_http_tests.rs"]
mod fileops_http_tests;

#[cfg(test)]
mod coded_error_tests {
    use super::*;

    #[test]
    fn a_coded_body_names_the_code_and_leaves_empty_params_out() {
        assert_eq!(
            coded_body(401, ErrorCode::InvalidCatalogId, &[]),
            json!({"message": "invalidCatalogId", "expected": true})
        );
        assert_eq!(
            coded_body(
                422,
                ErrorCode::MoveTooManyFiles,
                &["501".into(), "500".into()]
            ),
            json!({"message": "moveTooManyFiles", "expected": true, "params": ["501", "500"]})
        );
        // Server faults are never "expected", so the interface offers no retry hint for them.
        assert_eq!(
            coded_body(500, ErrorCode::FolderNotFound, &[])["expected"],
            json!(false)
        );
    }

    #[test]
    fn a_coded_response_carries_the_status() {
        assert_eq!(
            error_coded(404, ErrorCode::FolderNotFound, &[]).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            error_coded(422, ErrorCode::FolderNotFound, &["a".into()]).status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}

#[cfg(test)]
mod deadline_tests {
    #[test]
    fn a_disk_comparison_past_its_deadline_names_the_drive() {
        use super::{deadline_code, ErrorCode};
        assert_eq!(deadline_code("disk_sync_report").as_str(), ErrorCode::StorageTimeout.as_str());
        assert_eq!(deadline_code("list_printers").as_str(), ErrorCode::WebRequestTimeout.as_str());
    }
}
