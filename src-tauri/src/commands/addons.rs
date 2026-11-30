//! Tauri commands for the model splitter engine that ships inside the app: whether it is there,
//! and a first conversation with it. The desktop container carries the engine like the desktop
//! app; the web build has none and refuses with `addonUnavailable`.
use super::runtime_environment::RuntimeEnvironment;
use super::*;
use crate::addons::{self, AddonError, AddonState};
use splitter_protocol::client::{ClientError, ClientOptions, EngineClient, RequestOptions};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonStatusDto {
    /// False where there is no engine (unsupported platform).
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
pub struct EngineInfoDto {
    pub engine: String,
    pub version: String,
    pub protocol: u32,
    pub commands: Vec<String>,
    /// Name of the geometry module, `None` while the engine is the frame only.
    pub geometry: Option<String>,
    /// Optional abilities of commands (for example tilted connectors); empty for older engines.
    pub features: Vec<String>,
    pub ping_ms: u64,
}

pub(super) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const ENGINE_TIMEOUT: Duration = Duration::from_secs(15);

impl From<AddonError> for CmdError {
    fn from(error: AddonError) -> Self {
        match error {
            AddonError::Unavailable => CmdError::coded(ErrorCode::AddonUnavailable),
            AddonError::VersionMismatch { found, expected } => {
                CmdError::coded_with(ErrorCode::AddonVersionMismatch, [found, expected])
            }
            AddonError::EngineCheck(code) => {
                CmdError::coded_with(ErrorCode::AddonEngineFailed, [code])
            }
            AddonError::NotInstalled => CmdError::coded(ErrorCode::AddonNotInstalled),
        }
    }
}

pub(super) fn platform(_environment: &RuntimeEnvironment) -> Result<&'static str, AddonError> {
    addons::platform_key().ok_or(AddonError::Unavailable)
}

pub(super) fn engine_error(error: &ClientError) -> AddonError {
    match error {
        ClientError::Incompatible { .. } => AddonError::VersionMismatch {
            found: String::new(),
            expected: APP_VERSION.into(),
        },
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
    if let Some(path) = std::env::var_os(addons::ENGINE_ENV)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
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

fn status_dto(environment: &RuntimeEnvironment) -> AddonStatusDto {
    match platform(environment) {
        // The engine ships inside the app: it is "installed" whenever the program is there.
        Ok(_) => match engine_program(environment) {
            Ok(path) => AddonStatusDto {
                available: true,
                state: AddonState::Installed,
                installed_version: Some(APP_VERSION.into()),
                app_version: APP_VERSION.into(),
                size_bytes: std::fs::metadata(path).ok().map(|m| m.len()),
                installing: false,
            },
            Err(_) => AddonStatusDto {
                available: true,
                state: AddonState::NotInstalled,
                installed_version: None,
                app_version: APP_VERSION.into(),
                size_bytes: None,
                installing: false,
            },
        },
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
pub fn get_addon_status(environment: State<'_, RuntimeEnvironment>) -> CmdResult<AddonStatusDto> {
    Ok(status_dto(&environment))
}

/// Starts the engine, asks who it is and what it can do, and stops it again.
#[tauri::command(async)]
pub fn splitter_engine_info(
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<EngineInfoDto> {
    let program = engine_program(&environment)?;
    let mut client = EngineClient::spawn(&program, &client_options()).map_err(|e| {
        log_engine_failure(&e, &[]);
        CmdError::from(engine_error(&e))
    })?;
    let fail = |client: &EngineClient, e: ClientError| {
        log_engine_failure(&e, &client.stderr_tail());
        CmdError::from(engine_error(&e))
    };
    let capabilities = match client.request(
        splitter_protocol::cmd::CAPABILITIES,
        serde_json::Value::Null,
        RequestOptions::timeout(ENGINE_TIMEOUT),
    ) {
        Ok(value) => value,
        Err(e) => return Err(fail(&client, e)),
    };
    let capabilities: splitter_protocol::Capabilities = serde_json::from_value(capabilities)
        .map_err(|_| fail(&client, ClientError::Protocol("capabilities".into())))?;
    let started = Instant::now();
    if let Err(e) = client.request(
        splitter_protocol::cmd::PING,
        serde_json::Value::Null,
        RequestOptions::timeout(ENGINE_TIMEOUT),
    ) {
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
        geometry: capabilities
            .geometry
            .map(|g| format!("{} {}", g.name, g.version)),
        features: capabilities.features,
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
            (
                AddonError::VersionMismatch {
                    found: "1".into(),
                    expected: "2".into(),
                },
                "addonVersionMismatch",
            ),
            (
                AddonError::EngineCheck("timeout".into()),
                "addonEngineFailed",
            ),
            (AddonError::NotInstalled, "addonNotInstalled"),
        ];
        for (error, code) in cases {
            let cmd = CmdError::from(error);
            assert_eq!(cmd.message, code);
            assert!(cmd.expected);
        }
    }

    #[test]
    fn the_container_asks_for_the_engine_like_the_desktop() {
        let container = RuntimeEnvironment { container: true };
        assert_eq!(platform(&container), platform(&RuntimeEnvironment { container: false }));
        let json = serde_json::to_value(status_dto(&container)).unwrap();
        for key in [
            "available",
            "state",
            "installedVersion",
            "appVersion",
            "sizeBytes",
            "installing",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
    }
}
