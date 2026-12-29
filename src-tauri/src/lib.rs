mod drag_storage;
use crate::commands::DesktopJobs;
pub use katalog_core::archive;
mod commands;
mod printer_sync;
pub use katalog_core::db;
pub mod diagnostics;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod exit_teardown;
pub use katalog_core::filament_check;
pub use katalog_core::geometry;
mod linux_menu;
mod log_target;
pub use katalog_core::obj;
// Printer connection: connection and sync logic.
pub use katalog_core::printer_link;
pub use katalog_core::safe_file;
mod model_picker_window;
mod settings_window;
mod single_instance;
mod slicers;
mod window_access;
#[cfg(feature = "step-preview")]
pub use katalog_core::step;
pub use katalog_core::stl;
pub use katalog_core::tagging;
pub use katalog_core::threemf;
mod addons;
mod startup;
mod startup_error;
mod testbuild;
mod tray;
mod updater;

use std::sync::Mutex;

use tauri::Manager;

/// Connection, migration report, catalog path, trash folder and the instance lock.
type StorageResult = Result<
    (
        rusqlite::Connection,
        Option<db::MigrationReport>,
        std::path::PathBuf,
        std::path::PathBuf,
        Option<db::instance_lock::InstanceLock>,
    ),
    startup_error::StartupFailure,
>;

/// Opens everything startup needs from disk. Failures are returned with the offending
/// path so the user can be told what to fix. Folder checks precede catalog writes;
/// opening the catalog can migrate it before a later database operation fails.
fn open_storage(app: &tauri::App) -> StorageResult {
    use startup_error::{StartupFailure, StartupStage};
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| StartupFailure::new(StartupStage::DataFolder, std::path::Path::new(""), e))?;
    open_storage_at(&app_data_dir)
}

fn open_storage_at(app_data_dir: &std::path::Path) -> StorageResult {
    use startup_error::{StartupFailure, StartupStage};
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| StartupFailure::new(StartupStage::DataFolder, app_data_dir, e))?;
    harden_permissions(app_data_dir);
    let trash_dir = app_data_dir.join("trash");
    std::fs::create_dir_all(&trash_dir)
        .map_err(|e| StartupFailure::new(StartupStage::TrashFolder, &trash_dir, e))?;
    let db_path = app_data_dir.join("catalog.db");
    let db_path = if db_path.exists() {
        db_path
            .canonicalize()
            .map_err(|e| StartupFailure::new(StartupStage::Catalog, &db_path, e))?
    } else {
        db_path
    };
    let instance_lock = db::instance_lock::InstanceLock::from_env(&db_path, "desktop")
        .map_err(|e| StartupFailure::new(StartupStage::Catalog, &db_path, e))?;
    match commands::backup_on_version_change(&db_path, env!("CARGO_PKG_VERSION")) {
        commands::VersionBackup::Created(copy) => log::info!(target: "backup", "Sicherung vor dem Versionswechsel: {}", copy.display()),
        commands::VersionBackup::Failed(error) => log::warn!(target: "backup", "Sicherung vor dem Versionswechsel fehlgeschlagen: {error}"),
        commands::VersionBackup::NotNeeded => {}
    }
    let (conn, migration_report) = db::connect_with_report(&db_path)
        .map_err(|e| StartupFailure::new(StartupStage::Catalog, &db_path, e))?;
    harden_permissions(&db_path);
    Ok((conn, migration_report, db_path, trash_dir, instance_lock))
}

use katalog_core::safe_file::harden_permissions;

/// Indents continuation lines of a multi-line log message (e.g. a stack
/// trace) so they read as part of the same entry, not as separate log lines.
fn indent_continuation_lines(message: &str) -> String {
    message.replace('\n', "\n    ")
}

// Directories that folder and file operations must never write to (see
// `commands::reject_if_sensitive_path`); computed once at startup.
fn sensitive_dirs(app: &tauri::AppHandle) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(d) = app.path().config_dir() {
        dirs.push(d);
    }
    if let Ok(d) = app.path().data_dir() {
        dirs.push(d);
    }
    if let Ok(home) = app.path().home_dir() {
        dirs.push(home.join(".ssh"));
        dirs.push(home.join(".gnupg"));
        dirs.push(home.join(".password-store"));
        #[cfg(target_os = "macos")]
        dirs.push(home.join("Library"));
    }
    #[cfg(target_os = "linux")]
    for root in [
        "/etc", "/usr", "/bin", "/sbin", "/boot", "/root", "/var", "/sys", "/proc", "/dev",
    ] {
        dirs.push(std::path::PathBuf::from(root));
    }
    #[cfg(target_os = "windows")]
    for root in [
        "C:\\Windows",
        "C:\\Program Files",
        "C:\\Program Files (x86)",
    ] {
        dirs.push(std::path::PathBuf::from(root));
    }
    dirs
}

/// The report call of a slicer: 0 = ticket written. The inbox lies in the app data folder, which is found
/// without the app (same rule as Tauri's `app_data_dir`). Nothing is printed on success.
fn report_sliced_and_exit_code(
    request: Result<std::path::PathBuf, katalog_core::slicer_report::ReportError>,
    identifier: &str,
) -> i32 {
    use katalog_core::slicer_report as report;
    let Some(base) = dirs::data_dir() else {
        eprintln!("3MF Katalog Manager: the data folder of the user is unknown");
        return 2;
    };
    let inbox = base.join(identifier).join(report::INBOX_DIR);
    let output_name = std::env::var(report::OUTPUT_NAME_ENV).ok();
    match report::report_sliced(request, output_name.as_deref(), &inbox) {
        Ok(_) => 0,
        Err(error) => {
            eprintln!("3MF Katalog Manager: {error}");
            1
        }
    }
}

/// Puts the window check in front of every app command: the settings window may call only its own list
/// (`window_access`), and a call it may not make is rejected before the command runs.
fn restricted_by_window<F>(handler: F) -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static
where
    F: Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static,
{
    move |invoke| {
        let (label, command) = (invoke.message.webview_ref().label().to_string(), invoke.message.command().to_string());
        if window_access::allows(&label, &command) {
            return handler(invoke);
        }
        invoke.resolver.reject(commands::CmdError::from(format!("command is not available to the window '{label}'")));
        true
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    exit_teardown::skip_library_teardown();
    let context = tauri::generate_context!();
    testbuild::init(&context.config().identifier);
    // A slicer reports a sliced file (`--report-sliced <file>`): leave a ticket in the inbox and end.
    // Before the window and before any database access, so it works while the program is open, closed or busy.
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if let Some(request) = katalog_core::slicer_report::report_request(&args) {
        std::process::exit(report_sliced_and_exit_code(
            request,
            &context.config().identifier,
        ));
    }
    let mut builder = tauri::Builder::default();
    let allow_multiple = std::env::var(single_instance::ALLOW_MULTIPLE_ENV).ok();
    if single_instance::single_instance_enabled(cfg!(debug_assertions), allow_multiple.as_deref()) {
        // The singleton must claim its lock before any other plugin initializes.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            // Files of the second start wait in the backend; the frontend collects them.
            commands::queue_and_notify(
                app,
                commands::open_requests_from_args(&args, std::path::Path::new(&cwd)),
            );
            // A second start also wakes the intake of slicer reports (a start with `--report-sliced` ends before it gets here).
            commands::ingest_and_notify(app);
            if let Some(window) = app.get_webview_window("main") {
                single_instance::bring_to_front(&window);
            } else {
                log::warn!(target: "single_instance", "main window is unavailable");
            }
        }));
    }
    let mut log_builder = tauri_plugin_log::Builder::new().clear_targets();
    for kind in
        log_target::resolve_log_targets(&context.config().identifier, &context.package_info().name)
    {
        log_builder = log_builder.target(tauri_plugin_log::Target::new(kind));
    }
    // A path given at the first start is earlier than the window; it waits here.
    let pending_open = commands::PendingOpenFiles::default();
    if let Ok(cwd) = std::env::current_dir() {
        pending_open.push(commands::open_requests_from_args(&args, &cwd));
    }
    builder
        .manage(pending_open)
        .manage(commands::ExternalSources::default())
        .manage(commands::RuntimeEnvironment::current())
        // Thingiverse search: cache and request limits live in memory only.
        .manage(std::sync::Arc::new(katalog_core::thingiverse::Service::new()))
        .plugin(
            log_builder
                // Debug passes the plugin; the effective level is set at runtime with
                // log::set_max_level (verbose mode), see diagnostics::verbose.
                .level(log::LevelFilter::Debug)
                .level_for("tauri", log::LevelFilter::Info)
                // The plugin logs an unavailable release as ERROR; our check/download/install
                // commands keep their own feedback on the update/cmd targets.
                .level_for("tauri_plugin_updater", crate::diagnostics::verbose::updater_level())
                .level_for("tao", log::LevelFilter::Warn)
                .level_for("wry", log::LevelFilter::Warn)
                .level_for("reqwest", log::LevelFilter::Warn)
                .level_for("hyper", log::LevelFilter::Warn)
                .level_for("hyper_util", log::LevelFilter::Warn)
                .level_for("rustls", log::LevelFilter::Warn)
                .level_for("h2", log::LevelFilter::Warn)
                .level_for("mio", log::LevelFilter::Warn)
                .level_for("tokio", log::LevelFilter::Warn)
                .level_for("tracing", log::LevelFilter::Warn)
                .level_for("rusqlite", log::LevelFilter::Warn)
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(4))
                .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
                .format(|out, message, record| {
                    let message = indent_continuation_lines(&message.to_string());
                    out.finish(format_args!(
                        "{} {:<5} [{}] {}",
                        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                        record.level(),
                        record.target(),
                        message
                    ))
                })
                .build(),
        )
        // Size and maximized state survive a restart. POSITION is left out on purpose: the plugin restores any saved
        // rectangle that touches a monitor, which can leave the title bar off-screen after a monitor was removed.
        // VISIBLE is left out too: the startup code decides when the window is shown.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                // The other windows keep their size in the catalog settings, not in this file.
                .with_denylist(&[settings_window::SETTINGS_LABEL, model_picker_window::PICKER_LABEL])
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED
                        | tauri_plugin_window_state::StateFlags::FULLSCREEN,
                )
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(commands::NativeDragState::default());
            // The window is created last: if the data folder or catalog cannot be opened,
            // no webview exists whose commands would hit state that was never managed.
            let (mut conn, migration_report, db_path, trash_dir, instance_lock) = match open_storage(app) {
                Ok(storage) => storage,
                Err(failure) => {
                    startup_error::report_and_exit(app.handle(), &failure);
                    return Ok(());
                }
            };
            let previous_version = commands::remember_app_version(&conn, env!("CARGO_PKG_VERSION"))
                .unwrap_or_else(|error| {
                    log::warn!("Could not remember app version: {error:?}");
                    commands::PreviousAppVersion(None)
                });
            app.manage(previous_version);
            app.manage(commands::UpgradeReport(migration_report));
            commands::apply_verbose_state(&conn);
            diagnostics::log_startup(&conn);
            match db::cleanup_tag_fragments(&mut conn) {
                Ok(Some((files, removed, added))) => {
                    log::info!(target: "startup", "Umlaut-Bruchstück-Tags bereinigt: {files} Dateien, {removed} Tags entfernt, {added} ergänzt");
                }
                Ok(None) => {}
                Err(e) => log::error!(target: "startup", "cleaning up filename tag fragments failed: {e}"),
            }
            if let Err(e) = db::delete_unused_tags(&conn) {
                log::error!(target: "startup", "cleaning up orphaned tags failed: {e}");
            }
            commands::purge_expired_trash_on_startup(&conn, &trash_dir);
            match app.path().app_cache_dir().and_then(|cache| crate::drag_storage::DragStorage::new(&cache).map_err(Into::into)) {
                Ok(storage) => {
                    let storage = std::sync::Arc::new(storage);
                    storage.start_timer();
                    app.manage(storage);
                }
                Err(e) => log::warn!(target: "drag", "drag storage unavailable: {e}"),
            }
            let sensitive_dirs = sensitive_dirs(app.handle());
            // Mirrors the stored close wish so the window hook never touches the database lock.
            let close_behavior = tray::CloseBehavior::from_db(&conn);
            let wants_tray = close_behavior.action() == tray::CloseAction::Tray;
            app.manage(close_behavior);
            // Keep ownership across connection replacement and background work.
            app.manage(instance_lock);
            app.manage(commands::AppState {
                import_jobs: commands::ImportJobs::for_app(app.handle().clone()),
                db: Mutex::new(conn),
                trash_dir,
                db_path,
                sensitive_dirs,
            });
            let hash_handle = app.handle().clone();
            std::thread::spawn(move || {
                if let Some(state) = hash_handle.try_state::<commands::AppState>() {
                    commands::backfill_content_hashes(&state);
                }
            });
            let modified_handle = app.handle().clone();
            std::thread::spawn(move || {
                if let Some(state) = modified_handle.try_state::<commands::AppState>() {
                    commands::backfill_file_modified_at(&state);
                }
            });
            // Re-checks the verbose-logging switch hourly so it turns itself off
            // within an hour of expiring, even on a long-running session.
            let verbose_handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
                if let Some(state) = verbose_handle.try_state::<commands::AppState>() {
                    if let Ok(conn) = state.db.lock() {
                        commands::apply_verbose_state(&conn);
                    }
                }
            });
            app.manage(commands::ApprovedTargets::default());
            app.manage(commands::ApprovedCatalogParents::default());
            let waker = printer_sync::spawn_background(app.handle().clone());
            app.manage(waker);
            app.manage(commands::DroppedImages::default());
            app.manage(commands::DiagnosticsState::default());
            app.manage(commands::UpdaterState::default());
            let splitter = commands::SplitterState::default();
            app.manage(commands::AiBridgeState::new(&splitter));
            app.manage(splitter);
            // Remembered AI access comes back with a new token; a failure shows in the status
            // and never keeps the app from starting.
            commands::splitter_ai_autostart(app.handle());
            app.manage(commands::ImagePacksState::default());
            commands::sync_linux_menu_path();
            // Reports that slicers left while the program was closed.
            commands::ingest_and_notify(app.handle());
            startup::create_window(app)?;
            if wants_tray {
                // A failed build (e.g. no appindicator library) leaves the behavior at "quit".
                let container = commands::RuntimeEnvironment::current().container;
                let behavior = app.state::<tray::CloseBehavior>();
                if let Err(error) = behavior.apply(tray::CloseAction::Tray, container, &tray::AppTray(app.handle().clone())) {
                    log::info!(target: "tray", "tray unavailable: {error:?}");
                }
            }
            // Product name from the active config (differs for the preview variant) plus
            // the version, taken straight from Cargo.toml.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title(&format!("{} {}", app.package_info().name, env!("CARGO_PKG_VERSION")));
            }
            Ok(())
        })
        // Observe every dropped path in the backend: import authorization is based
        // on this single-use, expiring proof (otherwise a compromised frontend could report arbitrary paths as a
        // "drop"). Ordering assumption: this handler runs synchronously in the same
        // event loop iteration in which Tauri forwards the drop event to the frontend -
        // the following IPC call `import_dropped` is therefore always processed after it.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let container = window.state::<commands::RuntimeEnvironment>().container;
                if let Some(behavior) = window.try_state::<tray::CloseBehavior>() {
                    if behavior.decide(container, window.label()) == tray::CloseDecision::Hide {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                // The settings window belongs to the main window: it goes away with it, also when the main
                // window only hides in the tray (a settings window alone would stay on screen and keep the app alive).
                // It first gets a moment (bounded) to store a change still waiting in its debounce.
                if window.label() == "main" {
                    model_picker_window::destroy(window.app_handle());
                    settings_window::destroy_after_flush(window.app_handle());
                }
            }
            if matches!(event, tauri::WindowEvent::Destroyed) && window.label() == "main" {
                model_picker_window::destroy(window.app_handle());
                settings_window::destroy_after_flush(window.app_handle());
            }
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                if window.try_state::<commands::NativeDragState>().is_some_and(|state| state.is_active()) { return; }
                window.state::<commands::AppState>().import_jobs.observe_drop(paths);
                if let Some(images) = window.try_state::<commands::DroppedImages>() {
                    images.observe_drop(paths);
                }
            }
        })
        .invoke_handler(restricted_by_window(tauri::generate_handler![
            commands::get_ui_settings,
            commands::set_ui_setting,
            commands::migrate_ui_settings,
            startup::frontend_ready,
            settings_window::open_settings_window,
            settings_window::settings_window_ready,
            settings_window::set_settings_window_title,
            settings_window::focus_main_window,
            settings_window::close_settings_window,
            settings_window::wait_for_settings_flush,
            settings_window::get_settings_window_prefs,
            settings_window::set_settings_window_prefs,
            model_picker_window::open_model_picker_window,
            model_picker_window::model_picker_ready,
            model_picker_window::set_model_picker_title,
            model_picker_window::choose_picked_model,
            model_picker_window::close_model_picker_window,
            model_picker_window::get_model_picker_prefs,
            model_picker_window::set_model_picker_prefs,
            model_picker_window::set_model_picker_size,
            startup::save_window_theme,
            commands::discard_archive_imports,
            commands::start_import,
            commands::start_dropped_import,
            commands::start_adopt_import,
            commands::start_archive_import,
            commands::cancel_import,
            commands::get_import_result,
            commands::get_import_state,
            commands::list_file_summaries,
            commands::list_source_folders,
            commands::add_source_folder,
            commands::remove_source_folder,
            commands::get_source_check_on_start,
            commands::set_source_check_on_start,
            commands::scan_source_folders,
            commands::import_source_files,
            commands::reject_source_files,
            commands::list_rejected_count,
            commands::reset_rejected_source_files,
            commands::list_companions,
            commands::pick_companion_files,
            commands::add_companion,
            commands::remove_companion,
            commands::restore_companion,
            commands::companion_open_info,
            commands::open_companion,
            commands::reveal_companion,
            commands::companion_image_data,
            commands::list_file_images,
            commands::list_all_file_tags,
            commands::list_files_by_ids,
            commands::list_folders,
            commands::create_folder,
            commands::move_file_to_folder,
            commands::move_files_to_folder,
            commands::rename_file,
            commands::preview_date_rename,
            commands::apply_date_rename,
            commands::rename_folder,
            commands::move_folder,
            commands::pick_folder_path,
            commands::register_catalog_base_dir,
            commands::register_existing_catalog_base_dir,
            commands::default_catalog_parent,
            commands::preview_catalog_dir,
            commands::create_catalog_dir,
            commands::get_data_paths,
            commands::get_bug_report_url,
            commands::open_data_folder,
            commands::open_in_file_manager,
            commands::reveal_in_file_manager,
            commands::list_tag_counts,
            commands::list_filament_spools,
            commands::check_filament,
            commands::add_filament_spool,
            commands::update_filament_spool,
            commands::set_spool_print_temperatures,
            commands::delete_filament_spool,
            commands::restock_filament_spool,
            commands::consume_resin,
            commands::list_printers,
            commands::get_last_printer_for_file,
            commands::add_printer,
            commands::rename_printer,
            commands::update_printer_details,
            commands::set_printer_image,
            commands::reorder_printers,
            commands::list_printer_history,
            commands::get_print_statistics,
            commands::delete_printer,
            commands::add_unit,
            commands::update_unit,
            commands::delete_unit,
            commands::reorder_units,
            commands::load_spool,
            commands::unload_spool,
            commands::get_import_rename_enabled,
            commands::set_import_rename_enabled,
            commands::get_printer_link_enabled,
            commands::set_printer_link_enabled,
            commands::list_printer_connections,
            commands::test_printer_connection,
            commands::clear_printer_api_key,
            commands::remove_printer_connection,
            commands::include_older_printer_history,
            commands::sync_printers_now,
            commands::list_open_printer_jobs,
            commands::preview_printer_job,
            commands::get_printer_job_thumbnail,
            commands::ignore_printer_job,
            commands::set_printer_job_failure,
            commands::confirm_printer_jobs,
            commands::pick_and_read_image,
            commands::read_dropped_image,
            commands::add_tag,
            commands::remove_tag,
            commands::rename_tag,
            commands::merge_tags,
            commands::list_suggested_auto_tags,
            commands::block_auto_tag,
            commands::unblock_auto_tag,
            commands::list_blocked_auto_tags,
            commands::get_auto_tagging,
            commands::set_auto_tagging,
            commands::get_print_technology,
            commands::set_print_technology,
            commands::get_slicer_report_setup,
            commands::set_slicer_report_enabled,
            commands::send_slicer_test_report,
            commands::list_slicer_reports,
            commands::resolve_slicer_report,
            commands::import_slicer_report,
            commands::delete_file,
            commands::set_print_status,
            commands::set_favorite,
            commands::mark_file_viewed,
            commands::add_to_queue,
            commands::remove_from_queue,
            commands::reorder_queue,
            commands::upload_custom_image,
            commands::set_render_snapshot,
            commands::set_source_url,
            commands::set_license,
            commands::set_creator,
            commands::rescan_file_metadata,
            commands::export_catalog,
            commands::import_catalog,
            commands::list_print_log_entries,
            commands::add_print_log_entry,
            commands::delete_print_log_entry,
            commands::import_files,
            commands::import_folder,
            commands::import_dropped,
            commands::inspect_archives,
            commands::archive_target_conflicts,
            commands::extract_archives,
            commands::get_model_geometry,
            commands::export_model_as_stl,
            commands::get_drag_out_enabled,
            commands::set_drag_out_enabled,
            commands::start_file_drag,
            commands::get_thingiverse_settings,
            commands::set_thingiverse_enabled,
            commands::test_thingiverse_token,
            commands::remove_thingiverse_token,
            commands::thingiverse_search,
            commands::thingiverse_thing,
            commands::thingiverse_image,
            commands::open_thingiverse_thing,
            commands::read_plate_overview,
            commands::pick_and_register_slicer,
            commands::list_registered_slicers,
            commands::open_in_slicer,
            commands::open_in_slicer_many,
            commands::get_runtime_environment,
            commands::get_catalog_web_link,
            commands::has_network_filesystem_warning,
            commands::scan_installed_slicers,
            commands::scan_catalog_issues,
            commands::scan_catalog_disk,
            commands::apply_catalog_disk_sync,
            commands::count_known_copies,
            commands::list_known_copies,
            commands::reset_known_copies,
            commands::run_start_sync,
            commands::get_sync_on_start,
            commands::set_sync_on_start,
            commands::get_sync_auto_add,
            commands::set_sync_auto_add,
            commands::delete_files,
            commands::remove_files_from_catalog,
            commands::remove_unreachable_files,
            commands::folder_removal_summary,
            commands::remove_folder_from_catalog,
            commands::folder_trash_summary,
            commands::trash_folder,
            commands::reset_catalog,
            commands::list_trash,
            commands::restore_file,
            commands::restore_files,
            commands::delete_file_permanently,
            commands::empty_trash,
            commands::list_collections,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::add_files_to_collection,
            commands::remove_file_from_collection,
            commands::reorder_collection,
            commands::list_collection_files,
            commands::list_file_collections,
            commands::list_bundles,
            commands::create_bundle,
            commands::update_bundle,
            commands::add_files_to_bundle,
            commands::remove_files_from_bundle,
            commands::dissolve_bundle,
            commands::update_bundle_member,
            commands::get_app_version,
            commands::is_preview_build,
            commands::take_open_requests,
            commands::get_external_geometry,
            commands::release_external_source,
            commands::add_external_to_catalog,
            commands::get_close_behavior,
            commands::set_close_behavior,
            commands::set_tray_labels,
            commands::get_linux_menu_status,
            commands::set_linux_menu_enabled,
            commands::answer_linux_menu_prompt,
            commands::has_step_preview,
            commands::check_app_update,
            commands::get_update_channel,
            commands::set_update_channel,
            commands::download_app_update,
            commands::discard_app_update,
            commands::install_app_update,
            commands::get_addon_status,
            commands::list_image_packs,
            commands::list_available_image_packs,
            commands::install_image_pack,
            commands::install_image_pack_file,
            commands::remove_image_pack,
            commands::image_pack_image,
            commands::splitter_engine_info,
            commands::splitter_cut_plane,
            commands::splitter_run,
            commands::splitter_list_objects,
            commands::splitter_describe_model,
            commands::splitter_cancel,
            commands::splitter_memory_available,
            commands::splitter_discard,
            commands::splitter_keep_sessions,
            commands::splitter_session_geometry,
            commands::splitter_model_geometry,
            commands::splitter_save_to_catalog,
            commands::splitter_export_parts,
            commands::splitter_plan_save,
            commands::splitter_ai_status,
            commands::splitter_ai_set_enabled,
            commands::splitter_ai_set_preview,
            commands::splitter_ai_preview_reply,
            commands::splitter_ai_set_palette,
            commands::splitter_ai_offer_model,
            commands::splitter_ai_proposals,
            commands::splitter_ai_approve,
            commands::splitter_ai_reject,
            commands::splitter_ai_dismiss,
            commands::splitter_ai_open_result,
            commands::splitter_ai_cancel,
            commands::open_release_url,
            commands::open_discord_invite,
            commands::open_source_url,
            commands::get_upgrade_notice,
            commands::dismiss_upgrade_notice,
            commands::open_update_backup_folder,
            commands::get_verbose_logging,
            commands::set_verbose_logging,
            commands::get_bug_report_info,
            commands::preview_log_export,
            commands::save_log_export,
            commands::open_log_folder,
            commands::open_bug_report_form,
        ]))
        .build(context)
        .expect("error while building tauri application")
        .run(|_app, _event| {
            if let (tauri::RunEvent::Exit, Some(storage)) = (&_event, _app.try_state::<std::sync::Arc<crate::drag_storage::DragStorage>>()) {
                storage.cleanup();
            }
            // AI access ends with the app: revoke, close the channel, remove socket and token file.
            if let (tauri::RunEvent::Exit, Some(ai)) = (&_event, _app.try_state::<commands::AiBridgeState>()) {
                ai.stop();
            }
            // Dock click on macOS while the window is hidden in the tray.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { has_visible_windows, .. } = _event {
                if tray::reopen_needs_window(has_visible_windows) {
                    tray::show_main_window(_app);
                }
            }
            // macOS hands "Open with" files over as an event, never as arguments (also at the first start).
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &_event {
                let args: Vec<String> = std::iter::once(String::new()).chain(urls.iter().map(|u| u.to_string())).collect();
                commands::queue_and_notify(_app, commands::open_requests_from_args(&args, std::path::Path::new("/")));
                tray::show_main_window(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuation_lines_are_indented() {
        assert_eq!(indent_continuation_lines("single line"), "single line");
        assert_eq!(
            indent_continuation_lines("panic message\nat src/lib.rs:1\nat main"),
            "panic message\n    at src/lib.rs:1\n    at main"
        );
    }
}
