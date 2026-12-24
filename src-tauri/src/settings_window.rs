//! The settings as a window of their own (desktop and Docker desktop).
//!
//! The window loads the same front end as the main window, marked by `?window=settings`. Everything it
//! shows is read from the backend by itself; the two windows tell each other about changes with events
//! (`settings-changed`, `settings-action`, `settings-goto`, `settings-main-state`, `settings-ready`).
//! What this module owns: creating or focusing the window, its size rules, and the remembered size.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use katalog_core::db::settings_window::{self as prefs, SizeMode, WindowSize};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Listener, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::commands::{lock_db, AppState, CmdResult};

pub const SETTINGS_LABEL: &str = "settings";
pub(crate) const MAIN_LABEL: &str = "main";

/// Event names; `src/lib/settingsEvents.ts` carries the same strings and a test keeps both in step.
pub const EVENT_GOTO: &str = "settings-goto";
/// The main window goes away: the settings window stores what is still waiting, then answers with `EVENT_FLUSHED`.
pub const EVENT_FLUSH: &str = "settings-flush";
pub const EVENT_FLUSHED: &str = "settings-flushed";
/// The backend showed the window itself (the page did not report ready in time); the page starts settling its size then.
pub const EVENT_SHOWN: &str = "settings-shown";
/// The longest the settings window gets to answer the flush request; closing never waits longer.
const FLUSH_WAIT_MS: u64 = 800;

/// Opens in this size unless a size was kept (logical pixels).
const STANDARD_SIZE: (f64, f64) = (900.0, 640.0);
/// The window cannot be made smaller than this.
const MIN_SIZE: (f64, f64) = (640.0, 480.0);
/// Space left free next to a window that fills the screen (side, top and bottom with the title bar).
const SCREEN_MARGIN: (f64, f64) = (16.0, 96.0);
/// A window that never reports "ready" (a page that failed to load) is still shown after this long.
pub(crate) const SHOW_RESERVE_MS: u64 = 3000;
/// Wait after showing before the placement is repeated, so the first configure event has arrived.
const PLACE_AGAIN_DELAY_MS: u64 = 250;

static OPEN_LOCK: Mutex<()> = Mutex::new(());

/// Counts the settings windows opened and closed. The waiting thread of a window that never reports "ready" compares
/// the value it saw at creation with the current one: any change means its window was closed or replaced meanwhile.
static WINDOW_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Whether the waiting thread of a window may still show it: it is still the same window (no close or newer window
/// since), it still exists, and it is not visible yet.
pub(crate) fn should_show_after_reserve(generation_at_open: u64, current_generation: u64, still_exists: bool, is_visible: bool) -> bool {
    generation_at_open == current_generation && still_exists && !is_visible
}

pub(crate) fn only_label(actual: &str, expected: &str) -> CmdResult<()> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("command is not available to the window '{actual}'").into())
    }
}

/// A section or target name comes from the page and ends up in an address: letters, digits, `-` and `_` only.
pub(crate) fn valid_section(value: &str) -> bool {
    !value.is_empty() && value.len() <= 40 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Address of the settings page, with the section to open on.
pub(crate) fn settings_page(section: Option<&str>) -> String {
    match section.filter(|value| valid_section(value)) {
        Some(section) => format!("index.html?window=settings&section={section}"),
        None => "index.html?window=settings".to_string(),
    }
}

pub(crate) fn clean_title(title: &str) -> String {
    let cleaned: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    if cleaned.trim().is_empty() { "Settings".to_string() } else { cleaned }
}

/// Limits a size to the visible screen area (smaller screen, monitor gone) and never below the minimum:
/// the minimum wins if the screen is even smaller.
pub(crate) fn fit_size(wanted: (f64, f64), min: (f64, f64), area: Option<(f64, f64)>) -> (f64, f64) {
    let (mut width, mut height) = wanted;
    if let Some((area_width, area_height)) = area {
        width = width.min(area_width - SCREEN_MARGIN.0);
        height = height.min(area_height - SCREEN_MARGIN.1);
    }
    (width.max(min.0).round(), height.max(min.1).round())
}

/// The inner height that makes the whole window (inner plus title bar and borders) fit into `area_height`;
/// `None` when it fits already or the numbers are not usable. Never below the minimum height.
pub(crate) fn height_to_fit_outer(inner_height: f64, outer_height: f64, area_height: f64, min_height: f64) -> Option<f64> {
    if !(inner_height > 0.0 && outer_height >= inner_height && area_height > 0.0) || outer_height <= area_height {
        return None;
    }
    let fitted = (inner_height - (outer_height - area_height)).max(min_height).round();
    (fitted < inner_height).then_some(fitted)
}

/// Keep a remembered size only while it fits the current screen; otherwise use the standard size.
pub(crate) fn initial_size(prefs: &prefs::Prefs, area: Option<(f64, f64)>) -> (f64, f64) {
    let wanted = match (prefs.mode, prefs.size) {
        (SizeMode::Never, _) | (_, None) => STANDARD_SIZE,
        (_, Some(size)) => (f64::from(size.width), f64::from(size.height)),
    };
    let fitted = fit_size(wanted, MIN_SIZE, area);
    if fitted != wanted {
        fit_size(STANDARD_SIZE, MIN_SIZE, area)
    } else {
        fitted
    }
}

/// Usable area (logical px) of the monitor the window is on; `None` if no monitor is known.
pub(crate) fn screen_area(window: &WebviewWindow) -> Option<(f64, f64)> {
    let monitor = window.current_monitor().ok().flatten().or_else(|| window.primary_monitor().ok().flatten())?;
    let area = monitor.work_area().size;
    let scale = monitor.scale_factor();
    (scale > 0.0 && area.width > 0 && area.height > 0)
        .then(|| (f64::from(area.width) / scale, f64::from(area.height) / scale))
}

/// Centers over the main window, clamped to its monitor's work area (all physical pixels).
pub(crate) fn centered_origin(
    main_pos: (i32, i32), main_size: (u32, u32),
    area_pos: (i32, i32), area_size: (u32, u32), outer: (u32, u32),
) -> (i32, i32) {
    let axis = |main: i32, main_size: u32, start: i32, area: u32, window: u32| {
        let wanted = i64::from(main) + (i64::from(main_size) - i64::from(window)) / 2;
        let start = i64::from(start);
        let end = start + (i64::from(area) - i64::from(window)).max(0);
        wanted.clamp(start, end).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    };
    (axis(main_pos.0, main_size.0, area_pos.0, area_size.0, outer.0),
     axis(main_pos.1, main_size.1, area_pos.1, area_size.1, outer.1))
}

/// The outer size is only believable when it is not smaller than the inner size. A window that was never shown can
/// report a stale or empty outer size (Tao on Linux seeds it before the first configure event); then the inner size,
/// which is known from the start, stands in for it (the frame is missing, which only shifts the centre by a few pixels).
/// `None` when neither is usable.
pub(crate) fn plausible_outer(outer: (u32, u32), inner: (u32, u32)) -> Option<((u32, u32), bool)> {
    if inner.0 == 0 || inner.1 == 0 { return None; }
    if outer.0 >= inner.0 && outer.1 >= inner.1 { Some((outer, true)) } else { Some((inner, false)) }
}

/// Set while the first placement used an unconfirmed size; the next show repeats the placement once.
static PLACE_AGAIN: AtomicBool = AtomicBool::new(false);

/// Move to the main monitor before measuring so mixed-DPI displays use the destination scale.
/// `first` is false for the repeat after showing: the window is visible then and is not moved to the corner first.
/// True when the size could only be estimated, so placing should be repeated once the window is shown.
pub(crate) fn place_on_monitor(created: &WebviewWindow, main: &WebviewWindow, first: bool, min_size: (f64, f64)) -> bool {
    let Some(monitor) = main.current_monitor().ok().flatten().or_else(|| main.primary_monitor().ok().flatten()) else { return false };
    let area = monitor.work_area();
    if area.size.width == 0 || area.size.height == 0 { return false; }
    if first {
        let _ = created.set_position(tauri::PhysicalPosition::new(area.position.x, area.position.y));
    }
    if let (Ok(inner), Ok(outer), Ok(scale)) = (created.inner_size(), created.outer_size(), created.scale_factor()) {
        let min_height = min_size.1 * scale;
        if let Some(height) = height_to_fit_outer(f64::from(inner.height), f64::from(outer.height), f64::from(area.size.height), min_height) {
            let _ = created.set_size(tauri::PhysicalSize::new(inner.width, height as u32));
        }
    }
    let (Ok(outer), Ok(inner)) = (created.outer_size(), created.inner_size()) else { return false };
    let Some((outer, confirmed)) = plausible_outer((outer.width, outer.height), (inner.width, inner.height)) else {
        log::warn!(target: "settings_window", "the window '{}' reports no usable size yet; placing it after it is shown", created.label());
        return true;
    };
    let main_pos = main.outer_position().unwrap_or(area.position);
    let main_size = main.outer_size().unwrap_or(area.size);
    let (x, y) = centered_origin(
        (main_pos.x, main_pos.y), (main_size.width, main_size.height),
        (area.position.x, area.position.y), (area.size.width, area.size.height),
        outer,
    );
    // Native Wayland compositors may ignore absolute placement; keep transient_for as their hint.
    if let Err(error) = created.set_position(tauri::PhysicalPosition::new(x, y)) {
        log::warn!(target: "settings_window", "could not position the window '{}': {error}", created.label());
    }
    first && !confirmed
}

/// Repeats the placement once, shortly after the window was shown, when the first one could only estimate the size:
/// by then the window system has reported the real frame and scale.
pub(crate) fn replace_after_show(app: &AppHandle, label: &'static str, min_size: (f64, f64), place_again: &AtomicBool) {
    if !place_again.swap(false, Ordering::AcqRel) { return; }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(PLACE_AGAIN_DELAY_MS));
        if let (Some(created), Some(main)) = (app.get_webview_window(label), app.get_webview_window(MAIN_LABEL)) {
            // A second miss stays a miss: no further attempts.
            place_on_monitor(&created, &main, false, min_size);
        }
    });
}

#[derive(Serialize, Clone)]
struct GotoPayload<'a> {
    section: &'a str,
}

pub(crate) fn focus(window: &WebviewWindow) {
    // A failed step must not stop the rest: a hidden or minimized window still has to come forward.
    for (step, result) in [("unminimize", window.unminimize()), ("show", window.show()), ("set_focus", window.set_focus())] {
        if let Err(error) = result {
            log::warn!(target: "settings_window", "could not {step} the window '{}': {error}", window.label());
        }
    }
}

/// Opens the settings window, or brings the open one forward. `section` names a settings target or section;
/// an open window is told to go there (`settings-goto`), a new one starts there. Returns whether a window was created.
///
/// `async` on purpose: a synchronous command runs on the thread that owns the windows, and creating a window from
/// there blocks on itself (a deadlock on Windows, see the Tauri documentation of `WebviewWindowBuilder`).
#[tauri::command]
pub async fn open_settings_window(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    section: Option<String>,
    title: String,
) -> CmdResult<bool> {
    only_label(window.label(), MAIN_LABEL)?;
    let section = section.filter(|value| valid_section(value));
    let _open = OPEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window(SETTINGS_LABEL) {
        if let Some(section) = section.as_deref() {
            if let Err(error) = app.emit_to(SETTINGS_LABEL, EVENT_GOTO, GotoPayload { section }) {
                log::warn!(target: "settings_window", "could not send the section to the open window: {error}");
            }
        }
        focus(&existing);
        return Ok(false);
    }
    let conn = lock_db(&state)?;
    let remembered = prefs::get_prefs(&conn).unwrap_or_else(|error| {
        log::warn!(target: "settings_window", "could not read the remembered size: {error:?}");
        prefs::Prefs { mode: SizeMode::Ask, size: None }
    });
    drop(conn);
    let (width, height) = initial_size(&remembered, screen_area(&window));
    let builder = WebviewWindowBuilder::new(&app, SETTINGS_LABEL, WebviewUrl::App(settings_page(section.as_deref()).into()))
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
        .map_err(|e| format!("settings window: {e}"))?;
    // A new window starts a new generation; the lock above keeps opens apart, `destroy` bumps it on every close.
    let generation = WINDOW_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    match builder.build() {
        Ok(created) => {
            PLACE_AGAIN.store(place_on_monitor(&created, &window, true, MIN_SIZE), Ordering::Release);
            let reserve = created.clone();
            let reserve_app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(SHOW_RESERVE_MS));
                // Same label is not enough: a newer window has it too, so the generation decides.
                let still_exists = reserve_app.get_webview_window(SETTINGS_LABEL).is_some_and(|w| w.label() == reserve.label());
                let visible = reserve.is_visible().unwrap_or(true);
                if should_show_after_reserve(generation, WINDOW_GENERATION.load(Ordering::SeqCst), still_exists, visible) {
                    log::warn!(target: "settings_window", "the page did not report ready; showing the window anyway");
                    let _ = reserve.show();
                    replace_after_show(&reserve_app, SETTINGS_LABEL, MIN_SIZE, &PLACE_AGAIN);
                    // Tells the page the window is visible now, so its size settling starts here.
                    let _ = reserve_app.emit_to(SETTINGS_LABEL, EVENT_SHOWN, ());
                }
            });
            Ok(true)
        }
        Err(tauri::Error::WebviewLabelAlreadyExists(_) | tauri::Error::WindowLabelAlreadyExists(_)) => {
            if let Some(existing) = app.get_webview_window(SETTINGS_LABEL) {
                focus(&existing);
            }
            Ok(false)
        }
        Err(error) => Err(format!("could not open the settings window: {error}").into()),
    }
}

/// The page has drawn its first frame: show the window (it was created hidden to avoid a white flash).
#[tauri::command]
pub fn settings_window_ready(app: AppHandle, window: WebviewWindow) -> CmdResult<()> {
    only_label(window.label(), SETTINGS_LABEL)?;
    focus(&window);
    replace_after_show(&app, SETTINGS_LABEL, MIN_SIZE, &PLACE_AGAIN);
    Ok(())
}

/// Sets the title bar of the settings window (it follows the language chosen in the window). Only the settings window
/// may call it and only its own title changes: there is no target argument, unlike the generic window permission.
#[tauri::command]
pub fn set_settings_window_title(window: WebviewWindow, title: String) -> CmdResult<()> {
    only_label(window.label(), SETTINGS_LABEL)?;
    window.set_title(&clean_title(&title)).map_err(|error| format!("could not set the window title: {error}").into())
}

/// Brings the main window forward (an action asked of it from the settings window).
#[tauri::command]
pub fn focus_main_window(app: AppHandle, window: WebviewWindow) -> CmdResult<()> {
    only_label(window.label(), SETTINGS_LABEL)?;
    match app.get_webview_window(MAIN_LABEL) {
        Some(main) => {
            focus(&main);
            Ok(())
        }
        None => Err("the main window is unavailable".into()),
    }
}

/// Closes the settings window without the size question (the main window asks for it, for example after a reset).
#[tauri::command]
pub fn close_settings_window(app: AppHandle, window: WebviewWindow) -> CmdResult<()> {
    if !matches!(window.label(), MAIN_LABEL | SETTINGS_LABEL) {
        return only_label(window.label(), MAIN_LABEL);
    }
    destroy(&app);
    Ok(())
}

/// Waits for the answer of the settings window, but not longer than `limit`; true when it came in time.
pub(crate) fn wait_for_ack(receiver: &mpsc::Receiver<()>, limit: Duration) -> bool {
    receiver.recv_timeout(limit).is_ok()
}

static FLUSHING: AtomicBool = AtomicBool::new(false);

/// The main window is going away: asks the settings window to store a change still waiting in its debounce,
/// waits at most `FLUSH_WAIT_MS` for the answer, then destroys it. Never blocks the caller (the event loop could
/// not deliver the answer then), and several calls in a row (close request, then destroyed) run one flush.
pub(crate) fn destroy_after_flush(app: &AppHandle) {
    if app.get_webview_window(SETTINGS_LABEL).is_none() || FLUSHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let (sender, receiver) = mpsc::channel();
    let listener = app.once(EVENT_FLUSHED, move |_| { let _ = sender.send(()); });
    if let Err(error) = app.emit_to(SETTINGS_LABEL, EVENT_FLUSH, ()) {
        log::warn!(target: "settings_window", "could not ask the settings window to store its changes: {error}");
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if !wait_for_ack(&receiver, Duration::from_millis(FLUSH_WAIT_MS)) {
            log::warn!(target: "settings_window", "the settings window did not answer the flush request in time");
            app.unlisten(listener);
        }
        destroy(&app);
        FLUSHING.store(false, Ordering::SeqCst);
    });
}

/// The main window calls this before it closes itself: on Windows it takes the windows it owns with it at once,
/// which would cut off the flush started by its close request. Bounded like the flush itself.
#[tauri::command]
pub async fn wait_for_settings_flush(window: WebviewWindow) -> CmdResult<()> {
    only_label(window.label(), MAIN_LABEL)?;
    tauri::async_runtime::spawn_blocking(|| wait_while(&FLUSHING, Duration::from_millis(FLUSH_WAIT_MS * 2)))
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn wait_while(flag: &AtomicBool, limit: Duration) {
    let start = std::time::Instant::now();
    while flag.load(Ordering::SeqCst) && start.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Destroys the settings window if it exists.
pub(crate) fn destroy(app: &AppHandle) {
    // Whatever waits to show the window must not touch it (or a successor) from now on.
    WINDOW_GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        if let Err(error) = window.destroy() {
            log::warn!(target: "settings_window", "could not close the settings window: {error}");
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefsDto {
    /// `ask`, `always` or `never`.
    mode: &'static str,
    width: Option<u32>,
    height: Option<u32>,
}

fn dto(prefs: prefs::Prefs) -> PrefsDto {
    PrefsDto { mode: prefs.mode.as_str(), width: prefs.size.map(|s| s.width), height: prefs.size.map(|s| s.height) }
}

#[tauri::command]
pub fn get_settings_window_prefs(window: WebviewWindow, state: State<'_, AppState>) -> CmdResult<PrefsDto> {
    only_label(window.label(), SETTINGS_LABEL)?;
    let conn = lock_db(&state)?;
    Ok(dto(prefs::get_prefs(&conn)?))
}

/// Changes what is remembered about the window. Every argument is optional; `reset_size` forgets the size
/// (and wins over a size given with it).
#[tauri::command]
pub fn set_settings_window_prefs(
    window: WebviewWindow,
    state: State<'_, AppState>,
    mode: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    reset_size: Option<bool>,
) -> CmdResult<PrefsDto> {
    only_label(window.label(), SETTINGS_LABEL)?;
    let mode = mode
        .map(|value| SizeMode::parse(&value).ok_or_else(|| format!("unknown size mode '{value}'")))
        .transpose()?;
    let size = match (width, height) {
        (Some(width), Some(height)) => {
            let size = WindowSize { width, height };
            if !size.is_valid() {
                return Err(format!("window size {width}x{height} is out of range").into());
            }
            Some(size)
        }
        (None, None) => None,
        _ => return Err("width and height go together".to_string().into()),
    };
    let conn = lock_db(&state)?;
    if let Some(mode) = mode {
        prefs::set_mode(&conn, mode)?;
    }
    if reset_size == Some(true) {
        prefs::reset_size(&conn)?;
    } else if let Some(size) = size {
        prefs::set_size(&conn, size)?;
    }
    Ok(dto(prefs::get_prefs(&conn)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_for_the_flush_ends_with_it_or_at_the_limit() {
        let flag = std::sync::Arc::new(AtomicBool::new(true));
        let start = std::time::Instant::now();
        wait_while(&flag, Duration::from_millis(60));
        assert!(start.elapsed() >= Duration::from_millis(60));
        let other = flag.clone();
        let done = std::thread::spawn(move || other.store(false, Ordering::SeqCst));
        wait_while(&flag, Duration::from_secs(10));
        assert!(start.elapsed() < Duration::from_secs(5));
        done.join().unwrap();
    }

    #[test]
    fn reserve_shows_only_the_same_hidden_existing_window() {
        assert!(should_show_after_reserve(3, 3, true, false));
        assert!(!should_show_after_reserve(3, 4, true, false), "a newer window or a close happened");
        assert!(!should_show_after_reserve(3, 3, false, false), "the window is gone");
        assert!(!should_show_after_reserve(3, 3, true, true), "already shown by the page");
    }

    #[test]
    fn generation_only_grows() {
        let before = WINDOW_GENERATION.fetch_add(1, Ordering::SeqCst);
        assert!(WINDOW_GENERATION.load(Ordering::SeqCst) > before);
    }

    #[test]
    fn plausible_outer_rejects_stale_sizes() {
        // Tao seeds the outer size of a window that was never shown (Linux) with its position, here (0, 0).
        assert_eq!(plausible_outer((0, 0), (900, 640)), Some(((900, 640), false)));
        assert_eq!(plausible_outer((900, 0), (900, 640)), Some(((900, 640), false)));
        assert_eq!(plausible_outer((120, 80), (900, 640)), Some(((900, 640), false)));
        // A real frame (title bar and borders) is kept.
        assert_eq!(plausible_outer((916, 678), (900, 640)), Some(((916, 678), true)));
        assert_eq!(plausible_outer((900, 640), (900, 640)), Some(((900, 640), true)));
        // Without a usable inner size nothing can be estimated.
        assert_eq!(plausible_outer((0, 0), (0, 0)), None);
        assert_eq!(plausible_outer((916, 678), (900, 0)), None);
    }

    #[test]
    fn fallback_size_centres_instead_of_using_the_corner() {
        // With a (0, 0) outer size the origin would be the main window's centre; the estimate centres properly.
        let (outer, _) = plausible_outer((0, 0), (900, 640)).unwrap();
        assert_eq!(centered_origin((200, 100), (1200, 800), (0, 0), (1920, 1080), outer), (350, 180));
        assert_eq!(centered_origin((200, 100), (1200, 800), (0, 0), (1920, 1080), (0, 0)), (800, 500));
    }

    #[test]
    fn section_names_are_plain_words() {
        for ok in ["quellordner", "sourceFolders", "slicer-meldungen", "a_b", "x1"] {
            assert!(valid_section(ok), "{ok}");
        }
        for bad in ["", "a b", "a&b=c", "../x", "x?y", "ü", "a/b", &"a".repeat(41)] {
            assert!(!valid_section(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_page_address_carries_a_valid_section_only() {
        assert_eq!(settings_page(None), "index.html?window=settings");
        assert_eq!(settings_page(Some("slicers")), "index.html?window=settings&section=slicers");
        assert_eq!(settings_page(Some("x&window=main")), "index.html?window=settings");
        assert_eq!(settings_page(Some("")), "index.html?window=settings");
    }

    #[test]
    fn a_title_loses_control_characters_and_never_ends_up_empty() {
        assert_eq!(clean_title("Einstellungen"), "Einstellungen");
        assert_eq!(clean_title("A\nB\u{0}C"), "ABC");
        assert_eq!(clean_title("  "), "Settings");
        assert_eq!(clean_title(&"x".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn height_shrinks_by_the_part_that_sticks_out() {
        // 640 inner + 32 title bar = 672 outer in a 600 area: 72 too much.
        assert_eq!(height_to_fit_outer(640.0, 672.0, 600.0, 480.0), Some(568.0));
        // Fits already, or unusable numbers: untouched.
        assert_eq!(height_to_fit_outer(640.0, 672.0, 700.0, 480.0), None);
        assert_eq!(height_to_fit_outer(640.0, 600.0, 500.0, 480.0), None);
        assert_eq!(height_to_fit_outer(640.0, 672.0, 0.0, 480.0), None);
        // Never below the minimum.
        assert_eq!(height_to_fit_outer(500.0, 532.0, 400.0, 480.0), Some(480.0));
        assert_eq!(height_to_fit_outer(480.0, 512.0, 400.0, 480.0), None);
    }

    #[test]
    fn centers_over_main_and_clamps_to_work_area() {
        assert_eq!(centered_origin((200, 100), (1200, 800), (0, 0), (1920, 1080), (900, 640)), (350, 180));
        // A smaller main window still shares its center with settings.
        assert_eq!(centered_origin((800, 400), (400, 300), (0, 0), (1920, 1080), (900, 640)), (550, 230));
        assert_eq!(centered_origin((0, 0), (400, 300), (0, 40), (1920, 1040), (900, 640)), (0, 40));
        assert_eq!(centered_origin((1700, 900), (400, 300), (0, 40), (1920, 1040), (900, 640)), (1020, 440));
        // Negative monitor origin and physical dimensions (including scaled displays).
        assert_eq!(centered_origin((-2400, -200), (1600, 1000), (-2560, -400), (2560, 1440), (1200, 800)), (-2200, -100));
        // Minimum size can exceed a tiny work area: keep the title bar reachable.
        assert_eq!(centered_origin((0, 0), (400, 300), (0, 0), (800, 600), (900, 700)), (0, 0));
    }

    #[test]
    fn fit_size_respects_screen_and_minimum() {
        // Plenty of room: unchanged.
        assert_eq!(fit_size((900.0, 640.0), MIN_SIZE, Some((1920.0, 1080.0))), (900.0, 640.0));
        // A kept size larger than the screen is cut to the screen area minus the margin.
        assert_eq!(fit_size((3000.0, 2000.0), MIN_SIZE, Some((1366.0, 768.0))), (1350.0, 672.0));
        // A tiny screen (small Docker desktop): the minimum wins.
        assert_eq!(fit_size((900.0, 640.0), MIN_SIZE, Some((700.0, 500.0))), (684.0, 480.0));
        assert_eq!(fit_size((900.0, 640.0), MIN_SIZE, Some((600.0, 400.0))), (640.0, 480.0));
        // No monitor known: only the minimum applies.
        assert_eq!(fit_size((100.0, 100.0), MIN_SIZE, None), (640.0, 480.0));
    }

    #[test]
    fn the_initial_size_follows_the_remembered_one_unless_never() {
        let kept = prefs::Prefs { mode: SizeMode::Ask, size: Some(WindowSize { width: 1000, height: 700 }) };
        let screen = Some((1920.0, 1080.0));
        assert_eq!(initial_size(&kept, screen), (1000.0, 700.0));
        assert_eq!(initial_size(&prefs::Prefs { mode: SizeMode::Always, ..kept }, screen), (1000.0, 700.0));
        assert_eq!(initial_size(&prefs::Prefs { mode: SizeMode::Never, ..kept }, screen), STANDARD_SIZE);
        assert_eq!(initial_size(&prefs::Prefs { mode: SizeMode::Ask, size: None }, screen), STANDARD_SIZE);
        // A saved size from a larger monitor no longer takes precedence.
        let oversized = prefs::Prefs { mode: SizeMode::Always, size: Some(WindowSize { width: 2000, height: 1400 }) };
        assert_eq!(initial_size(&oversized, screen), STANDARD_SIZE);
        // The standard size itself is limited on a small screen.
        assert_eq!(initial_size(&prefs::Prefs { mode: SizeMode::Ask, size: None }, Some((800.0, 600.0))), (784.0, 504.0));
    }

    #[test]
    fn the_flush_wait_is_bounded() {
        let (sender, receiver) = mpsc::channel::<()>();
        // No answer: gives up after the limit instead of waiting on.
        let started = std::time::Instant::now();
        assert!(!wait_for_ack(&receiver, Duration::from_millis(30)));
        assert!(started.elapsed() < Duration::from_millis(500));
        // An answer that is already there passes at once; so does one that arrives in time.
        sender.send(()).unwrap();
        assert!(wait_for_ack(&receiver, Duration::from_millis(30)));
        drop(sender);
        // A listener that went away counts as no answer, not as a hang.
        assert!(!wait_for_ack(&receiver, Duration::from_millis(30)));
    }

    #[test]
    fn the_title_command_is_for_the_settings_window_only_and_never_takes_a_target() {
        assert!(only_label(MAIN_LABEL, SETTINGS_LABEL).is_err());
        assert!(only_label("model-1", SETTINGS_LABEL).is_err());
        assert!(only_label(SETTINGS_LABEL, SETTINGS_LABEL).is_ok());
        assert_eq!(clean_title("Param\u{0}ètres\n"), "Paramètres");
        assert_eq!(clean_title("\n"), "Settings");
        assert_eq!(clean_title(&"x".repeat(200)).chars().count(), 80);
        // No label argument: the command signature has only the calling window and the text.
        let source = include_str!("settings_window.rs");
        let start = source.find("pub fn set_settings_window_title").unwrap();
        assert!(source[start..start + 120].contains("window: WebviewWindow, title: String)"));
    }

    #[test]
    fn only_the_named_window_passes() {
        assert!(only_label("main", MAIN_LABEL).is_ok());
        assert!(only_label(SETTINGS_LABEL, SETTINGS_LABEL).is_ok());
        for label in ["", "MAIN", "model-1", "other"] {
            assert!(only_label(label, MAIN_LABEL).is_err(), "{label:?}");
            assert!(only_label(label, SETTINGS_LABEL).is_err(), "{label:?}");
        }
        assert!(only_label(MAIN_LABEL, SETTINGS_LABEL).is_err());
    }

    /// The capability of the settings window grants the event channel and the few window state reads its close flow
    /// needs, and nothing that reaches files, the shell or other windows.
    #[test]
    fn the_settings_window_capability_stays_minimal() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../capabilities/settings-window.json")).unwrap();
        assert_eq!(json["windows"], serde_json::json!([SETTINGS_LABEL]));
        let permissions: Vec<&str> = json["permissions"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
        let allowed = [
            "core:event:default",
            "core:window:allow-is-maximized",
            "core:window:allow-is-fullscreen",
            "core:window:allow-is-minimized",
            "log:default",
        ];
        for permission in &permissions {
            assert!(allowed.contains(permission), "unexpected permission {permission}");
        }
        assert!(permissions.contains(&"core:event:default"), "missing permission core:event:default");
        // Closing goes through `close_settings_window`, which checks the caller; the window may not destroy itself.
        assert!(!permissions.iter().any(|p| p.contains("destroy") || p.contains("close")), "the window must not close itself");
        // The generic title permission takes a target label and would reach the main window: the title goes through an app command.
        assert!(!permissions.iter().any(|p| p.contains("set-title") || p.contains("set_title")));
        for forbidden in ["shell", "fs:", "dialog", "updater", "opener", "http", "process"] {
            assert!(!permissions.iter().any(|p| p.contains(forbidden)), "{forbidden}");
        }
    }

    /// The main window may grow only by the new event traffic: its capability must still name the main window alone.
    #[test]
    fn the_main_capability_does_not_cover_the_settings_window() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(json["windows"], serde_json::json!([MAIN_LABEL]));
    }
}
