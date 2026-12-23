//! The window that chooses the model of the splitter (desktop and Docker desktop).
//!
//! It loads the same front end as the main window, marked by `?window=model-picker`, and may only read (see
//! `window_access`). It cannot send events either: what it wants from the main window goes through the commands here,
//! which check who asks. The main window tells it about a changed catalog with `model-picker-catalog-changed`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use katalog_core::db::model_picker::{self as prefs, View};
use katalog_core::db::settings_window::WindowSize;
use katalog_core::error_code::ErrorCode;
use katalog_core::read::GeometryErrorCode;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::commands::{lock_db, AppState, CmdError, CmdResult};
use crate::settings_window::{
    clean_title, fit_size, focus, only_label, place_on_monitor, replace_after_show, screen_area, should_show_after_reserve,
    valid_section, MAIN_LABEL, SHOW_RESERVE_MS,
};

pub const PICKER_LABEL: &str = "model-picker";
/// The user took a model. `src/lib/modelPicker.ts` carries the same string and a test keeps both in step.
pub const EVENT_CHOSEN: &str = "model-picker-chosen";

const STANDARD_SIZE: (f64, f64) = (1100.0, 700.0);
const MIN_SIZE: (f64, f64) = (640.0, 480.0);

static OPEN_LOCK: Mutex<()> = Mutex::new(());
/// Counts the windows opened and closed, so that a late step of one window never touches its successor.
static WINDOW_GENERATION: AtomicU64 = AtomicU64::new(0);
/// Set while the first placement could only estimate the size; the next show repeats the placement once.
static PLACE_AGAIN: AtomicBool = AtomicBool::new(false);

/// Address of the page, with the model the splitter has open. An id that is no plain word is left out.
fn picker_page(current: Option<&str>) -> String {
    match current.filter(|id| valid_section(id)) {
        Some(id) => format!("index.html?window=model-picker&current={id}"),
        None => "index.html?window=model-picker".to_string(),
    }
}

/// The remembered size, limited to the screen the main window is on.
fn initial_size(remembered: Option<WindowSize>, area: Option<(f64, f64)>) -> (f64, f64) {
    let wanted = remembered.map_or(STANDARD_SIZE, |size| (f64::from(size.width), f64::from(size.height)));
    fit_size(wanted, MIN_SIZE, area)
}

/// The window never stands alone: with the main window in the tray it is neither opened nor shown. A window
/// system that cannot tell must not keep the window from opening.
fn main_is_hidden(visible: tauri::Result<bool>) -> bool {
    matches!(visible, Ok(false))
}

/// Opens the window, or brings the open one forward. `async` for the same reason as `open_settings_window`:
/// creating a window from the thread that owns the windows blocks on itself.
#[tauri::command]
pub async fn open_model_picker_window(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    current: Option<String>,
    title: String,
) -> CmdResult<()> {
    only_label(window.label(), MAIN_LABEL)?;
    let _open = OPEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // The page stores its settings before it asks for this window; the main window can go to the tray meanwhile.
    if main_is_hidden(window.is_visible()) {
        return Ok(());
    }
    if let Some(existing) = app.get_webview_window(PICKER_LABEL) {
        focus(&existing);
        return Ok(());
    }
    let remembered = prefs::get_size(&*lock_db(&state)?).unwrap_or_else(|error| {
        log::warn!(target: "model_picker", "could not read the remembered size: {error:?}");
        None
    });
    let (width, height) = initial_size(remembered, screen_area(&window));
    let builder = WebviewWindowBuilder::new(&app, PICKER_LABEL, WebviewUrl::App(picker_page(current.as_deref()).into()))
        .title(clean_title(&title))
        .inner_size(width, height)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .resizable(true)
        // An owned window has no taskbar button on Windows: minimized, it would be hard to find again.
        .minimizable(false)
        .visible(false)
        .background_color(crate::startup::saved_background(&app))
        // Stays above the main window without being modal: owned by it on Windows, its child window on macOS,
        // transient for it on Linux.
        .parent(&window)
        .map_err(|e| format!("model picker window: {e}"))?;
    let generation = WINDOW_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let created = builder.build().map_err(|error| format!("could not open the model picker window: {error}"))?;
    PLACE_AGAIN.store(place_on_monitor(&created, &window, true, MIN_SIZE), Ordering::Release);
    // A page that never reports ready is shown anyway: its title bar can at least close it.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(SHOW_RESERVE_MS));
        let still_exists = app.get_webview_window(PICKER_LABEL).is_some();
        let visible = created.is_visible().unwrap_or(true);
        let main_gone = app.get_webview_window(MAIN_LABEL).is_none_or(|main| main_is_hidden(main.is_visible()));
        if !main_gone && should_show_after_reserve(generation, WINDOW_GENERATION.load(Ordering::SeqCst), still_exists, visible) {
            log::warn!(target: "model_picker", "the page did not report ready; showing the window anyway");
            let _ = created.show();
            replace_after_show(&app, PICKER_LABEL, MIN_SIZE, &PLACE_AGAIN);
        }
    });
    Ok(())
}

/// The page has drawn its first frame: show the window (it was created hidden to avoid a white flash).
#[tauri::command]
pub fn model_picker_ready(app: AppHandle, window: WebviewWindow) -> CmdResult<()> {
    only_label(window.label(), PICKER_LABEL)?;
    // The main window went to the tray while this one was being created: its close found nothing to close yet.
    if app.get_webview_window(MAIN_LABEL).is_none_or(|main| main_is_hidden(main.is_visible())) {
        destroy(&app);
        return Ok(());
    }
    focus(&window);
    replace_after_show(&app, PICKER_LABEL, MIN_SIZE, &PLACE_AGAIN);
    Ok(())
}

/// The title bar follows the language; only the calling window is touched.
#[tauri::command]
pub fn set_model_picker_title(window: WebviewWindow, title: String) -> CmdResult<()> {
    only_label(window.label(), PICKER_LABEL)?;
    window.set_title(&clean_title(&title)).map_err(|error| format!("could not set the window title: {error}").into())
}

#[derive(Serialize, Clone)]
struct Chosen {
    id: String,
}

/// Fails with the code the window knows when the file is gone. Any other trouble with it is for the splitter to name.
fn require_file(path: &Path) -> CmdResult<()> {
    match std::fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(CmdError::coded(ErrorCode::FileNotFound).with_code(GeometryErrorCode::NotFound))
        }
        _ => Ok(()),
    }
}

/// Hands the taken model to the main window, brings that forward and closes this window. The main window checks
/// that the model exists and can be split, and asks first when a result there is not saved. The file is looked for
/// here, because the 3D view, which would notice that it is gone, is not always shown.
#[tauri::command]
pub async fn choose_picked_model(app: AppHandle, window: WebviewWindow, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    only_label(window.label(), PICKER_LABEL)?;
    if !valid_section(&id) {
        return Err("not a model id".into());
    }
    let generation = WINDOW_GENERATION.load(Ordering::SeqCst);
    let path = {
        let conn = lock_db(&state)?;
        katalog_core::read::load_geometry_source(&conn, &id)?.path
    };
    // A network drive may take its time to answer.
    tauri::async_runtime::spawn_blocking(move || require_file(&path)).await.map_err(|error| error.to_string())??;
    // Closed or already answered (a second double click) meanwhile.
    if WINDOW_GENERATION.load(Ordering::SeqCst) != generation || app.get_webview_window(PICKER_LABEL).is_none() {
        return Ok(());
    }
    app.emit_to(MAIN_LABEL, EVENT_CHOSEN, Chosen { id }).map_err(|error| format!("could not hand over the model: {error}"))?;
    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        focus(&main);
    }
    destroy(&app);
    Ok(())
}

#[tauri::command]
pub fn close_model_picker_window(app: AppHandle, window: WebviewWindow) -> CmdResult<()> {
    if window.label() != MAIN_LABEL {
        only_label(window.label(), PICKER_LABEL)?;
    }
    destroy(&app);
    Ok(())
}

/// Destroys the window if it exists.
pub(crate) fn destroy(app: &AppHandle) {
    WINDOW_GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(PICKER_LABEL) {
        if let Err(error) = window.destroy() {
            log::warn!(target: "model_picker", "could not close the model picker window: {error}");
        }
    }
}

/// How the list was shown last. The fallback dialog of the main window uses the same memory.
#[tauri::command]
pub fn get_model_picker_prefs(state: State<'_, AppState>) -> CmdResult<Option<View>> {
    Ok(prefs::get_view(&*lock_db(&state)?)?)
}

#[tauri::command]
pub fn set_model_picker_prefs(state: State<'_, AppState>, prefs: View) -> CmdResult<()> {
    if prefs::set_view(&*lock_db(&state)?, &prefs)? {
        Ok(())
    } else {
        Err("the view of the model picker is out of range".into())
    }
}

/// Remembers the size the user gave the window (logical pixels). A maximized, fullscreen or minimized window has the
/// size of the screen, not one the user chose, and is left out.
#[tauri::command]
pub fn set_model_picker_size(window: WebviewWindow, state: State<'_, AppState>, width: u32, height: u32) -> CmdResult<()> {
    only_label(window.label(), PICKER_LABEL)?;
    let unusual = |state: tauri::Result<bool>| state.unwrap_or(false);
    if unusual(window.is_maximized()) || unusual(window.is_fullscreen()) || unusual(window.is_minimized()) {
        return Ok(());
    }
    if prefs::set_size(&*lock_db(&state)?, WindowSize { width, height })? {
        Ok(())
    } else {
        Err(format!("window size {width}x{height} is out of range").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_address_carries_a_plain_id_only() {
        assert_eq!(picker_page(None), "index.html?window=model-picker");
        assert_eq!(picker_page(Some("42")), "index.html?window=model-picker&current=42");
        assert_eq!(picker_page(Some("1&window=main")), "index.html?window=model-picker");
    }

    #[test]
    fn only_a_main_window_known_to_be_hidden_keeps_the_picker_away() {
        assert!(main_is_hidden(Ok(false)));
        assert!(!main_is_hidden(Ok(true)));
        assert!(!main_is_hidden(Err(tauri::Error::WindowNotFound)));
    }

    #[test]
    fn only_a_missing_file_is_refused_with_the_code_the_window_knows() {
        let dir = std::env::temp_dir().join(format!("model-picker-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("model.stl");
        std::fs::write(&file, b"solid").unwrap();
        assert!(require_file(&file).is_ok());
        std::fs::remove_file(&file).unwrap();
        let error = serde_json::to_value(require_file(&file).unwrap_err()).unwrap();
        assert_eq!(error["code"], "notFound");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_remembered_size_is_limited_to_the_screen() {
        let screen = Some((1366.0, 768.0));
        assert_eq!(initial_size(None, Some((1920.0, 1080.0))), STANDARD_SIZE);
        assert_eq!(initial_size(Some(WindowSize { width: 800, height: 600 }), screen), (800.0, 600.0));
        assert_eq!(initial_size(Some(WindowSize { width: 3000, height: 2000 }), screen), (1350.0, 672.0));
        assert_eq!(initial_size(None, Some((600.0, 400.0))), MIN_SIZE);
    }

    /// The window only listens. It cannot send events (the main window acts on some of them), open files or close itself.
    #[test]
    fn the_capability_only_listens_and_logs() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../capabilities/model-picker.json")).unwrap();
        assert_eq!(json["windows"], serde_json::json!([PICKER_LABEL]));
        assert_eq!(json["permissions"], serde_json::json!(["core:event:allow-listen", "core:event:allow-unlisten", "log:default"]));
    }
}
