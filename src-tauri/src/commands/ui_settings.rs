use super::*;
use katalog_core::ui_settings::{self, Settings, Values};

// File syncs must run off the UI thread, including recovery on the initial read.
async fn run<T: Send + 'static>(
    state: State<'_, AppState>,
    work: impl FnOnce(std::path::PathBuf) -> Result<T, ErrorCode> + Send + 'static,
) -> CmdResult<T> {
    let dir = state
        .db_path
        .parent()
        .ok_or_else(|| CmdError::coded(ErrorCode::UiSettingsUnavailable))?
        .to_owned();
    tauri::async_runtime::spawn_blocking(move || work(dir))
        .await
        .map_err(|_| CmdError::coded(ErrorCode::UiSettingsUnavailable))?
        .map_err(CmdError::coded)
}
/// The preferences plus the clock of the latest change per key, so that a window opened later (the
/// settings window is created anew every time) continues the same order as the window that stayed.
#[derive(serde::Serialize)]
pub struct UiSettingsSnapshot {
    #[serde(flatten)]
    settings: Settings,
    revisions: std::collections::BTreeMap<String, (u64, String)>,
}
#[tauri::command]
pub async fn get_ui_settings(state: State<'_, AppState>) -> CmdResult<UiSettingsSnapshot> {
    run(state, |dir| {
        let settings = ui_settings::get(&dir)?;
        Ok(UiSettingsSnapshot { settings, revisions: ui_settings::revisions() })
    }).await
}
#[tauri::command]
pub async fn set_ui_setting(
    state: State<'_, AppState>,
    key: String,
    value: Option<String>,
    rev: Option<u64>,
    source: Option<String>,
) -> CmdResult<()> {
    let revision = rev.zip(source);
    run(state, move |dir| ui_settings::set_ordered(&dir, key, value, revision)).await
}
#[tauri::command]
pub async fn migrate_ui_settings(
    state: State<'_, AppState>,
    values: Values,
) -> CmdResult<Settings> {
    run(state, move |dir| ui_settings::migrate(&dir, values)).await
}
