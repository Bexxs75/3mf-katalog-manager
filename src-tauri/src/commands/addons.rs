//! Tauri commands for add-on packages (the model splitter): status, install
//! with progress, cancel, remove, and a first conversation with the engine.
//!
//! Every command runs only on a user action. The desktop container and the web
//! build have no add-ons; there the commands refuse with `addonUnavailable`.
use super::runtime_environment::RuntimeEnvironment;
use super::*;
use crate::addons::{self, AddonError, AddonState, Phase};
use splitter_protocol::client::{ClientError, ClientOptions, EngineClient, RequestOptions};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::Manager;

#[derive(Default)]
pub struct AddonsState {
    running: AtomicBool,
    cancel: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonStatusDto {
    /// False where add-ons do not exist (container, unsupported platform).
    pub available: bool,
    pub state: AddonState,
    pub installed_version: Option<String>,
    pub app_version: String,
    /// Bytes on disk of the installed add-on.
    pub size_bytes: Option<u64>,
    pub installing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonProgress {
    pub phase: Phase,
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfoDto {
    pub engine: String,
    pub version: String,
    pub protocol: u32,
    pub commands: Vec<String>,
    /// Name of the geometry module, `None` while the engine is the frame only.
    pub geometry: Option<String>,
    pub ping_ms: u64,
}

pub(super) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const ENGINE_TIMEOUT: Duration = Duration::from_secs(15);

impl From<AddonError> for CmdError {
    fn from(error: AddonError) -> Self {
        match error {
            AddonError::Unavailable => CmdError::coded(ErrorCode::AddonUnavailable),
            AddonError::NotPublished => CmdError::coded(ErrorCode::AddonNotPublished),
            AddonError::Download(status) => CmdError::coded_with(ErrorCode::AddonDownloadFailed, [status.map(|s| s.to_string()).unwrap_or_default()]),
            AddonError::ManifestInvalid => CmdError::coded(ErrorCode::AddonManifestInvalid),
            AddonError::VersionMismatch { found, expected } => CmdError::coded_with(ErrorCode::AddonVersionMismatch, [found, expected]),
            AddonError::TooLarge => CmdError::coded(ErrorCode::AddonTooLarge),
            AddonError::Corrupt => CmdError::coded(ErrorCode::AddonCorrupt),
            AddonError::SignatureInvalid => CmdError::coded(ErrorCode::AddonSignatureInvalid),
            AddonError::DiskFull => CmdError::coded(ErrorCode::AddonDiskFull),
            AddonError::Write(kind) => CmdError::coded_with(ErrorCode::AddonWriteFailed, [kind]),
            AddonError::Cancelled => CmdError::expected("cancelled"),
            AddonError::EngineCheck(code) => CmdError::coded_with(ErrorCode::AddonEngineFailed, [code]),
            AddonError::NotInstalled => CmdError::coded(ErrorCode::AddonNotInstalled),
        }
    }
}

pub(super) fn platform(environment: &RuntimeEnvironment) -> Result<&'static str, AddonError> {
    if environment.container {
        return Err(AddonError::Unavailable);
    }
    addons::platform_key().ok_or(AddonError::Unavailable)
}

pub(super) fn addons_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> CmdResult<PathBuf> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("addons"))
}

/// The updater's own key, so add-ons are trusted exactly like updates.
fn pubkey<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<String, AddonError> {
    if cfg!(debug_assertions) {
        if let Some(key) = std::env::var(crate::updater::PUBKEY_ENV).ok().filter(|k| !k.trim().is_empty()) {
            return Ok(key);
        }
    }
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("pubkey"))
        .and_then(|key| key.as_str())
        .map(str::to_string)
        .ok_or(AddonError::SignatureInvalid)
}

fn base_url() -> String {
    if cfg!(debug_assertions) {
        if let Some(url) = std::env::var(addons::BASE_URL_ENV).ok().filter(|u| !u.trim().is_empty()) {
            return url;
        }
    }
    addons::release_base_url(APP_VERSION, cfg!(feature = "preview"))
}

pub(super) fn engine_error(error: &ClientError) -> AddonError {
    match error {
        ClientError::Incompatible { .. } => AddonError::VersionMismatch { found: String::new(), expected: APP_VERSION.into() },
        other => AddonError::EngineCheck(other.code().to_string()),
    }
}

pub(super) fn log_engine_failure(client_error: &ClientError, stderr: &[String]) {
    log::warn!(target: "addon", "Modell-Splitter antwortet nicht wie erwartet: {client_error}");
    for line in stderr.iter().rev().take(3).rev() {
        log::warn!(target: "addon", "  Engine: {line}");
    }
}

/// The engine program: the one named by `MFK_SPLITTER_ENGINE` (tests, development), else the
/// one the app ships next to its own executable.
pub(super) fn engine_program(environment: &RuntimeEnvironment) -> CmdResult<PathBuf> {
    let platform = platform(environment)?;
    if let Some(path) = std::env::var_os(addons::ENGINE_ENV).map(PathBuf::from).filter(|p| p.is_file()) {
        return Ok(path);
    }
    let exe = std::env::current_exe().map_err(|_| AddonError::NotInstalled)?;
    let dir = exe.parent().ok_or(AddonError::NotInstalled)?;
    Ok(addons::bundled_engine_path(dir, platform)?)
}

pub(super) fn client_options() -> ClientOptions {
    let mut options = ClientOptions::new("3mf-katalog-manager", APP_VERSION);
    options.handshake_timeout = ENGINE_TIMEOUT;
    options
}

/// Test start of a freshly unpacked engine: it must answer `hello` and report the app's version.
fn check_engine(program: &Path) -> Result<String, AddonError> {
    let client = EngineClient::spawn(program, &client_options()).map_err(|e| {
        log_engine_failure(&e, &[]);
        engine_error(&e)
    })?;
    let version = client.hello().version.clone();
    let _ = client.shutdown(Duration::from_secs(3));
    Ok(version)
}

fn status_dto(dir: &Path, environment: &RuntimeEnvironment, installing: bool) -> AddonStatusDto {
    match platform(environment) {
        Ok(platform) => {
            let status = addons::status(dir, APP_VERSION, platform);
            AddonStatusDto {
                available: true,
                state: status.state,
                installed_version: status.version,
                app_version: APP_VERSION.into(),
                size_bytes: status.size,
                installing,
            }
        }
        Err(_) => AddonStatusDto {
            available: false,
            state: AddonState::NotInstalled,
            installed_version: None,
            app_version: APP_VERSION.into(),
            size_bytes: None,
            installing: false,
        },
    }
}

#[tauri::command]
pub fn get_addon_status<R: tauri::Runtime>(app: tauri::AppHandle<R>, state: State<'_, AddonsState>, environment: State<'_, RuntimeEnvironment>) -> CmdResult<AddonStatusDto> {
    Ok(status_dto(&addons_dir(&app)?, &environment, state.running.load(Ordering::Relaxed)))
}

/// Clears the "running" flag however the install ends.
struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn install_addon<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AddonsState>,
    environment: State<'_, RuntimeEnvironment>,
    on_progress: Channel<AddonProgress>,
) -> CmdResult<AddonStatusDto> {
    let platform = platform(&environment)?;
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(CmdError::coded(ErrorCode::AddonBusy));
    }
    let guard = RunningGuard(&state.running);
    state.cancel.store(false, Ordering::SeqCst);
    let dir = addons_dir(&app)?;
    let key = pubkey(&app)?;
    let cancel = Arc::clone(&state.cancel);
    let environment = *environment;
    log::info!(target: "addon", "Modell-Splitter {APP_VERSION} ({platform}): Installation gestartet");
    let result = tauri::async_runtime::spawn_blocking(move || {
        let source = addons::HttpSource::new(&base_url())?;
        let request = addons::InstallRequest { addons_dir: &dir, version: APP_VERSION, platform, pubkey: &key };
        let mut last_phase = None;
        let installed = addons::install(&request, &source, &cancel, &mut |phase, done, total| {
            if last_phase != Some(phase) {
                log::info!(target: "addon", "Modell-Splitter: Schritt {phase:?}");
                last_phase = Some(phase);
            }
            let _ = on_progress.send(AddonProgress { phase, done, total });
        }, &check_engine)?;
        log::info!(target: "addon", "Modell-Splitter {} installiert ({} Bytes)", installed.version, installed.size);
        Ok::<_, AddonError>(status_dto(&dir, &environment, false))
    })
    .await
    .map_err(|e| e.to_string())?;
    drop(guard);
    result.map_err(|error| {
        if error == AddonError::Cancelled {
            log::info!(target: "addon", "Modell-Splitter: Installation abgebrochen");
        } else {
            log::warn!(target: "addon", "Modell-Splitter: Installation fehlgeschlagen: {error}");
        }
        CmdError::from(error)
    })
}

#[tauri::command]
pub fn cancel_addon_install(state: State<'_, AddonsState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command(async)]
pub fn remove_addon<R: tauri::Runtime>(app: tauri::AppHandle<R>, state: State<'_, AddonsState>, environment: State<'_, RuntimeEnvironment>) -> CmdResult<AddonStatusDto> {
    platform(&environment)?;
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(CmdError::coded(ErrorCode::AddonBusy));
    }
    let _guard = RunningGuard(&state.running);
    let dir = addons_dir(&app)?;
    addons::remove(&dir).inspect_err(|e| log::warn!(target: "addon", "Modell-Splitter: Entfernen fehlgeschlagen: {e}"))?;
    log::info!(target: "addon", "Modell-Splitter entfernt");
    Ok(status_dto(&dir, &environment, false))
}

/// Starts the engine, asks who it is and what it can do, and stops it again.
#[tauri::command(async)]
pub fn splitter_engine_info<R: tauri::Runtime>(app: tauri::AppHandle<R>, environment: State<'_, RuntimeEnvironment>) -> CmdResult<EngineInfoDto> {
    let program = engine_program(&environment)?;
    let mut client = EngineClient::spawn(&program, &client_options()).map_err(|e| {
        log_engine_failure(&e, &[]);
        CmdError::from(engine_error(&e))
    })?;
    let fail = |client: &EngineClient, e: ClientError| {
        log_engine_failure(&e, &client.stderr_tail());
        CmdError::from(engine_error(&e))
    };
    let capabilities = match client.request(splitter_protocol::cmd::CAPABILITIES, serde_json::Value::Null, RequestOptions::timeout(ENGINE_TIMEOUT)) {
        Ok(value) => value,
        Err(e) => return Err(fail(&client, e)),
    };
    let capabilities: splitter_protocol::Capabilities = serde_json::from_value(capabilities)
        .map_err(|_| fail(&client, ClientError::Protocol("capabilities".into())))?;
    let started = Instant::now();
    if let Err(e) = client.request(splitter_protocol::cmd::PING, serde_json::Value::Null, RequestOptions::timeout(ENGINE_TIMEOUT)) {
        return Err(fail(&client, e));
    }
    let ping_ms = started.elapsed().as_millis() as u64;
    let hello = client.hello().clone();
    let _ = client.shutdown(Duration::from_secs(3));
    log::info!(target: "addon", "Modell-Splitter {} antwortet (Protokoll {}, {ping_ms} ms)", hello.version, hello.protocol);
    Ok(EngineInfoDto {
        engine: hello.engine,
        version: hello.version,
        protocol: hello.protocol,
        commands: capabilities.commands,
        geometry: capabilities.geometry.map(|g| format!("{} {}", g.name, g.version)),
        ping_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_addon_error_has_a_registered_code() {
        let cases = [
            (AddonError::Unavailable, "addonUnavailable"),
            (AddonError::NotPublished, "addonNotPublished"),
            (AddonError::Download(Some(503)), "addonDownloadFailed"),
            (AddonError::Download(None), "addonDownloadFailed"),
            (AddonError::ManifestInvalid, "addonManifestInvalid"),
            (AddonError::VersionMismatch { found: "1".into(), expected: "2".into() }, "addonVersionMismatch"),
            (AddonError::TooLarge, "addonTooLarge"),
            (AddonError::Corrupt, "addonCorrupt"),
            (AddonError::SignatureInvalid, "addonSignatureInvalid"),
            (AddonError::DiskFull, "addonDiskFull"),
            (AddonError::Write("Other".into()), "addonWriteFailed"),
            (AddonError::Cancelled, "cancelled"),
            (AddonError::EngineCheck("timeout".into()), "addonEngineFailed"),
            (AddonError::NotInstalled, "addonNotInstalled"),
        ];
        for (error, code) in cases {
            let cmd = CmdError::from(error);
            assert_eq!(cmd.message, code);
            assert!(cmd.expected);
        }
        let cmd = CmdError::from(AddonError::Download(Some(503)));
        assert!(cmd.is(ErrorCode::AddonDownloadFailed, &["503"]));
        let cmd = CmdError::from(AddonError::VersionMismatch { found: "1".into(), expected: "2".into() });
        assert!(cmd.is(ErrorCode::AddonVersionMismatch, &["1", "2"]));
    }

    #[test]
    fn the_container_has_no_add_ons() {
        let container = RuntimeEnvironment { container: true };
        assert_eq!(platform(&container), Err(AddonError::Unavailable));
        let dto = status_dto(Path::new("/nonexistent"), &container, false);
        assert!(!dto.available);
        let json = serde_json::to_value(&dto).unwrap();
        for key in ["available", "state", "installedVersion", "appVersion", "sizeBytes", "installing"] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert_eq!(json["state"], "notInstalled");
    }

    fn mock_app(container: bool) -> tauri::App<tauri::test::MockRuntime> {
        tauri::test::mock_builder()
            .manage(RuntimeEnvironment { container })
            .manage(AddonsState::default())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap()
    }

    #[test]
    fn container_commands_refuse_before_any_file_or_network_work() {
        let app = mock_app(true);
        let refused = |error: CmdError| assert_eq!(error.message, "addonUnavailable");
        refused(remove_addon(app.handle().clone(), app.state(), app.state()).unwrap_err());
        refused(splitter_engine_info(app.handle().clone(), app.state()).unwrap_err());
        tauri::async_runtime::block_on(async {
            refused(install_addon(app.handle().clone(), app.state(), app.state(), Channel::new(|_| Ok(()))).await.unwrap_err());
        });
        assert!(!get_addon_status(app.handle().clone(), app.state(), app.state()).unwrap().available);
    }

    /// Full round trip with a real engine and a local release folder. Run by hand:
    /// `MFK_ADDON_E2E=1 MFK_ADDON_BASE_URL=http://127.0.0.1:<port> MFK_UPDATE_PUBKEY=<key>
    /// XDG_DATA_HOME=<empty temp dir> cargo test end_to_end_with_a_real_engine -- --ignored --nocapture`
    /// against a folder made by `release_assets.py splitter-package`/`splitter-manifest`
    /// and signed with a throwaway key.
    #[test]
    #[ignore = "needs a built engine package served over HTTP, see the doc comment"]
    fn end_to_end_with_a_real_engine() {
        if std::env::var("MFK_ADDON_E2E").as_deref() != Ok("1") {
            return;
        }
        let app = mock_app(false);
        let status = get_addon_status(app.handle().clone(), app.state(), app.state()).unwrap();
        println!("before: {status:?}");
        assert_eq!(status.state, AddonState::NotInstalled);
        let phases = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&phases);
        let installed = tauri::async_runtime::block_on(install_addon(
            app.handle().clone(),
            app.state(),
            app.state(),
            Channel::new(move |body| {
                if let tauri::ipc::InvokeResponseBody::Json(json) = body {
                    seen.lock().unwrap().push(json);
                }
                Ok(())
            }),
        ))
        .unwrap();
        println!("installed: {installed:?}");
        let phases = phases.lock().unwrap();
        println!("progress messages: {} (first {:?}, last {:?})", phases.len(), phases.first(), phases.last());
        assert_eq!(installed.state, AddonState::Installed);
        let info = splitter_engine_info(app.handle().clone(), app.state()).unwrap();
        println!("engine: {info:?}");
        assert_eq!(info.version, APP_VERSION);
        let removed = remove_addon(app.handle().clone(), app.state(), app.state()).unwrap();
        println!("after remove: {removed:?}");
        assert_eq!(removed.state, AddonState::NotInstalled);
        assert_eq!(splitter_engine_info(app.handle().clone(), app.state()).unwrap_err().message, "addonNotInstalled");
    }

    #[test]
    fn progress_is_camel_case() {
        let progress = AddonProgress { phase: Phase::Download, done: 1, total: Some(2) };
        assert_eq!(serde_json::to_value(&progress).unwrap(), serde_json::json!({"phase": "download", "done": 1, "total": 2}));
    }
}
