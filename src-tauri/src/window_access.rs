//! Which window may call which app command.
//!
//! The settings window runs the same front end as the main window, and Tauri's capabilities only restrict
//! plugin and core calls, not the app's own commands. So the app commands are restricted here, in one place:
//! every call passes `allows` before it reaches its command (see the wrapper around `generate_handler!` in `lib.rs`).
//! The settings window gets an explicit list of what the settings panel needs; the main window keeps everything.
//! The window that chooses the splitter's model gets a short list of its own that only reads the catalog.
//! A window with any other label gets nothing, and every registered command must be sorted into exactly one of the
//! lists `SETTINGS_WINDOW_COMMANDS`, `MODEL_PICKER_OWN_COMMANDS` and `MAIN_ONLY_COMMANDS` (a test enforces it), so a
//! new command is a deliberate decision, never an accident.

use crate::model_picker_window::PICKER_LABEL;
use crate::settings_window::{MAIN_LABEL, SETTINGS_LABEL};

/// The app commands the settings window may call: its own window calls, and the settings panel's reads and writes.
/// Not in here on purpose: everything that changes files or the catalog's contents (delete, trash, import, rename,
/// move, bundles, collections, printers, spools), starting a slicer, `open_settings_window` (main window only), and
/// `register_existing_catalog_base_dir` (only the main window's startup calls it).
/// `reset_catalog`, `import_catalog` and `export_catalog` are in: the panel runs them itself, each behind its own dialog.
pub(crate) const SETTINGS_WINDOW_COMMANDS: &[&str] = &[
    // The window itself.
    "settings_window_ready", "set_settings_window_title", "focus_main_window", "close_settings_window", "get_settings_window_prefs", "set_settings_window_prefs",
    // Stored preferences, theme and environment.
    "get_ui_settings", "set_ui_setting", "migrate_ui_settings", "save_window_theme", "get_runtime_environment",
    "has_network_filesystem_warning", "get_catalog_web_link",
    // Updates and version.
    "get_app_version", "is_preview_build", "open_release_url", "open_discord_invite", "check_app_update", "download_app_update",
    "discard_app_update", "install_app_update", "get_update_channel", "set_update_channel",
    // Slicers, catalog folder, backup and reset.
    "list_registered_slicers", "pick_and_register_slicer", "scan_installed_slicers",
    "open_in_file_manager", "export_catalog", "import_catalog", "reset_catalog", "pick_folder_path",
    // Source folders, start sync, auto tags.
    "list_source_folders", "add_source_folder", "remove_source_folder", "get_source_check_on_start", "set_source_check_on_start",
    "list_rejected_count", "reset_rejected_source_files",
    "count_known_copies", "list_known_copies", "reset_known_copies", "get_sync_on_start", "set_sync_on_start",
    "get_sync_auto_add", "set_sync_auto_add",
    "get_auto_tagging", "set_auto_tagging", "list_blocked_auto_tags", "unblock_auto_tag",
    // Single settings.
    "get_print_technology", "set_print_technology", "get_import_rename_enabled", "set_import_rename_enabled",
    "get_drag_out_enabled", "set_drag_out_enabled", "get_close_behavior", "set_close_behavior", "set_tray_labels",
    "get_linux_menu_status", "set_linux_menu_enabled", "answer_linux_menu_prompt",
    "get_slicer_report_setup", "set_slicer_report_enabled", "send_slicer_test_report", "list_slicer_reports", "resolve_slicer_report", "import_slicer_report",
    "get_thingiverse_settings", "set_thingiverse_enabled", "test_thingiverse_token", "remove_thingiverse_token",
    // Optional picture packs (installed into the app's data folder, never into the catalog) and their credits.
    "list_image_packs", "list_available_image_packs", "install_image_pack", "remove_image_pack", "image_pack_image",
    "install_image_pack_file",
    // AI access switch of the splitter.
    "splitter_ai_status", "splitter_ai_set_enabled", "splitter_ai_set_preview",
    // Diagnostics and bug report.
    "get_verbose_logging", "set_verbose_logging", "get_data_paths", "open_data_folder", "open_log_folder",
    "get_bug_report_info", "get_bug_report_url", "preview_log_export", "save_log_export", "open_bug_report_form",
];

/// The commands of the model picker window itself. What they store is only its own size and view.
pub(crate) const MODEL_PICKER_OWN_COMMANDS: &[&str] = &[
    "model_picker_ready", "set_model_picker_title", "choose_picked_model", "close_model_picker_window",
    "get_model_picker_prefs", "set_model_picker_prefs", "set_model_picker_size",
];

/// What the model picker window reads: the list, its pictures, the geometry of the preview, and the stored look
/// (theme, language, density) and whether to log in detail. No command that changes the catalog, a file or a setting
/// on request may ever be added here. (`get_ui_settings` sets a damaged settings file aside and `get_verbose_logging` ends an
/// expired log period, as at every start; the window cannot influence either.)
pub(crate) const MODEL_PICKER_READS: &[&str] = &[
    "list_file_summaries", "list_folders", "list_file_images", "get_model_geometry", "get_ui_settings", "get_runtime_environment",
    "get_verbose_logging",
];

/// Every registered app command only the main window may call. Together with `SETTINGS_WINDOW_COMMANDS` and
/// `MODEL_PICKER_OWN_COMMANDS` this is the complete handler list of `lib.rs`; some of its reads are also open to the
/// model picker (`MODEL_PICKER_READS`). `allows` does not read it (the main
/// window may call everything); it exists so that the test below makes every new command get a deliberate home.
#[cfg(test)]
pub(crate) const MAIN_ONLY_COMMANDS: &[&str] = &[
    "frontend_ready", "save_main_window_state", "open_settings_window", "wait_for_settings_flush", "open_model_picker_window", "discard_archive_imports", "start_import", "start_dropped_import",
    "start_adopt_import", "start_archive_import", "cancel_import", "get_import_result", "get_import_state",
    "list_file_summaries", "scan_source_folders", "import_source_files", "reject_source_files", "list_companions",
    "pick_companion_files", "add_companion", "remove_companion", "restore_companion", "companion_open_info",
    "open_companion", "reveal_companion", "companion_image_data", "list_file_images", "list_all_file_tags",
    "list_files_by_ids", "list_folders", "create_folder", "move_file_to_folder", "move_files_to_folder",
    "rename_file", "preview_date_rename", "apply_date_rename", "rename_folder", "move_folder",
    "register_catalog_base_dir", "register_existing_catalog_base_dir", "default_catalog_parent",
    "preview_catalog_dir", "create_catalog_dir", "reveal_in_file_manager", "list_tag_counts", "list_filament_spools",
    "check_filament", "add_filament_spool", "update_filament_spool", "set_spool_print_temperatures",
    "delete_filament_spool", "restock_filament_spool", "consume_resin", "list_printers", "get_last_printer_for_file",
    "add_printer", "rename_printer", "update_printer_details", "set_printer_image", "reorder_printers",
    "list_printer_history", "get_print_statistics", "delete_printer", "add_unit", "update_unit", "delete_unit",
    "reorder_units", "load_spool", "unload_spool", "get_printer_link_enabled", "set_printer_link_enabled",
    "list_printer_connections", "test_printer_connection", "clear_printer_api_key", "remove_printer_connection",
    "include_older_printer_history", "sync_printers_now", "list_open_printer_jobs", "preview_printer_job",
    "get_printer_job_thumbnail", "ignore_printer_job", "set_printer_job_failure", "confirm_printer_jobs",
    "pick_and_read_image", "read_dropped_image", "add_tag", "remove_tag", "rename_tag", "merge_tags",
    "list_suggested_auto_tags", "block_auto_tag", "delete_file", "set_print_status", "set_favorite",
    "mark_file_viewed", "add_to_queue", "remove_from_queue", "reorder_queue", "upload_custom_image",
    "set_render_snapshot", "set_source_url", "set_license", "set_creator", "rescan_file_metadata",
    "list_print_log_entries", "add_print_log_entry", "delete_print_log_entry", "import_files", "import_folder",
    "import_dropped", "inspect_archives", "archive_target_conflicts", "extract_archives", "get_model_geometry",
    "export_model_as_stl", "start_file_drag", "thingiverse_search", "thingiverse_thing", "thingiverse_image",
    "open_thingiverse_thing", "open_source_url", "read_plate_overview", "open_in_slicer", "open_in_slicer_many", "scan_catalog_issues", "scan_catalog_disk",
    "apply_catalog_disk_sync", "run_start_sync", "delete_files", "remove_files_from_catalog", "remove_unreachable_files",
    "folder_removal_summary", "remove_folder_from_catalog", "folder_trash_summary", "trash_folder", "list_trash",
    "restore_file", "restore_files", "delete_file_permanently", "empty_trash", "list_collections",
    "create_collection", "rename_collection", "delete_collection", "add_files_to_collection",
    "remove_file_from_collection", "reorder_collection", "list_collection_files", "list_file_collections",
    "list_bundles", "create_bundle", "update_bundle", "add_files_to_bundle", "remove_files_from_bundle",
    "dissolve_bundle", "update_bundle_member", "take_open_requests", "get_external_geometry",
    "release_external_source", "add_external_to_catalog", "has_step_preview", "get_addon_status",
    "splitter_engine_info", "splitter_cut_plane", "splitter_run", "splitter_list_objects",
    "splitter_describe_model", "splitter_cancel", "splitter_memory_available", "splitter_discard",
    "splitter_keep_sessions", "splitter_session_geometry", "splitter_model_geometry", "splitter_save_to_catalog",
    "splitter_export_parts", "splitter_plan_save", "splitter_ai_offer_model", "splitter_ai_proposals",
    "splitter_ai_preview_reply", "splitter_ai_set_palette", "splitter_ai_approve", "splitter_ai_reject", "splitter_ai_dismiss", "splitter_ai_open_result",
    "splitter_ai_cancel", "get_upgrade_notice", "dismiss_upgrade_notice", "open_update_backup_folder",
];

/// True when the window with this label may call the command. The main window may call everything, the settings
/// and the model picker window only their lists, and any other label nothing: one that shows up is unexpected.
pub(crate) fn allows(window_label: &str, command: &str) -> bool {
    if window_label == MAIN_LABEL {
        true
    } else if window_label == SETTINGS_LABEL {
        SETTINGS_WINDOW_COMMANDS.contains(&command)
    } else if window_label == PICKER_LABEL {
        MODEL_PICKER_OWN_COMMANDS.contains(&command) || MODEL_PICKER_READS.contains(&command)
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_window_gets_its_list_and_nothing_else() {
        for command in ["get_ui_settings", "set_ui_setting", "close_settings_window", "reset_catalog", "get_thingiverse_settings"] {
            assert!(allows(SETTINGS_LABEL, command), "{command}");
        }
        // The destructive and catalog-changing commands, slicer starts and the opener stay with the main window.
        for command in [
            "delete_files", "delete_file", "delete_file_permanently", "empty_trash", "trash_folder", "remove_folder_from_catalog",
            "remove_files_from_catalog", "remove_unreachable_files", "start_import", "start_dropped_import", "import_files", "import_folder", "extract_archives",
            "rename_file", "move_files_to_folder", "apply_date_rename", "apply_catalog_disk_sync", "open_in_slicer", "open_in_slicer_many",
            "delete_printer", "delete_filament_spool", "dissolve_bundle", "open_settings_window", "start_file_drag", "restore_files",
            "", "plugin:dialog|open",
        ] {
            assert!(!allows(SETTINGS_LABEL, command), "{command:?}");
        }
    }

    /// The exact list on purpose: a command added to the picker has to be added here too, after a look at what it does.
    #[test]
    fn the_model_picker_only_reads() {
        let allowed: Vec<&str> = registered_commands().into_iter().filter(|command| allows(PICKER_LABEL, command)).collect();
        let mut expected = vec![
            "choose_picked_model", "close_model_picker_window", "get_model_geometry", "get_model_picker_prefs", "get_runtime_environment",
            "get_ui_settings", "get_verbose_logging", "list_file_images", "list_file_summaries", "list_folders", "model_picker_ready",
            "set_model_picker_prefs", "set_model_picker_size", "set_model_picker_title",
        ];
        let mut sorted = allowed.clone();
        sorted.sort_unstable();
        expected.sort_unstable();
        assert_eq!(sorted, expected);
        for command in [
            "set_ui_setting", "migrate_ui_settings", "save_window_theme", "set_render_snapshot", "delete_files", "rename_file", "start_import",
            "open_in_slicer", "open_in_file_manager", "splitter_run", "splitter_save_to_catalog", "reset_catalog", "open_settings_window",
            "open_model_picker_window", "focus_main_window", "",
        ] {
            assert!(!allows(PICKER_LABEL, command), "{command:?}");
        }
        assert!(!allows(SETTINGS_LABEL, "choose_picked_model"));
    }

    #[test]
    fn the_main_window_keeps_every_command() {
        for command in ["delete_files", "reset_catalog", "open_settings_window", "get_ui_settings", "anything_else"] {
            assert!(allows(MAIN_LABEL, command), "{command}");
        }
    }

    #[test]
    fn any_other_window_gets_nothing() {
        for label in ["Settings", "settings2", "Main", "main ", "", "preview"] {
            for command in ["get_ui_settings", "close_settings_window", "delete_files", "reset_catalog", ""] {
                assert!(!allows(label, command), "{label:?} may not call {command:?}");
            }
        }
    }

    #[test]
    fn the_settings_window_does_not_register_the_catalog_folder() {
        assert!(!allows(SETTINGS_LABEL, "register_existing_catalog_base_dir"));
        assert!(allows(MAIN_LABEL, "register_existing_catalog_base_dir"));
    }

    /// The command names of `generate_handler![...]` in `lib.rs`: one `path::name,` entry per line.
    fn registered_commands() -> Vec<&'static str> {
        let lib = include_str!("lib.rs");
        let start = lib.find("tauri::generate_handler![").expect("handler list not found") + "tauri::generate_handler![".len();
        let end = start + lib[start..].find("]))").expect("handler list has no end");
        lib[start..end]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("//") && !line.starts_with("#["))
            .map(|line| line.trim_end_matches(',').rsplit("::").next().expect("entry"))
            .collect()
    }

    #[test]
    fn every_registered_command_is_sorted_into_exactly_one_list() {
        let registered = registered_commands();
        assert!(registered.len() > 100, "the handler list was not read ({} entries)", registered.len());
        let mut sorted_in: Vec<&str> = SETTINGS_WINDOW_COMMANDS.iter().chain(MODEL_PICKER_OWN_COMMANDS).chain(MAIN_ONLY_COMMANDS).copied().collect();
        let (mut registered_sorted, total) = (registered.clone(), sorted_in.len());
        sorted_in.sort_unstable();
        registered_sorted.sort_unstable();
        let mut unique = sorted_in.clone();
        unique.dedup();
        assert_eq!(total, unique.len(), "a command is in two lists or twice in one: {:?}", sorted_in.windows(2).filter(|p| p[0] == p[1]).collect::<Vec<_>>());
        let unsorted: Vec<_> = registered_sorted.iter().filter(|c| !unique.contains(c)).collect();
        let unknown: Vec<_> = unique.iter().filter(|c| !registered_sorted.contains(c)).collect();
        assert!(unsorted.is_empty(), "registered but in no list (decide who may call them): {unsorted:?}");
        assert!(unknown.is_empty(), "in a list but not registered: {unknown:?}");
    }

    #[test]
    fn the_list_has_no_duplicates_and_names_registered_commands() {
        let mut sorted = SETTINGS_WINDOW_COMMANDS.to_vec();
        sorted.sort_unstable();
        let before = sorted.len();
        sorted.dedup();
        assert_eq!(before, sorted.len(), "duplicate entries");
        // Every name must be a command of the handler list in lib.rs, so a rename cannot silently lock the panel out.
        let lib = include_str!("lib.rs");
        for command in SETTINGS_WINDOW_COMMANDS {
            let registered = lib.contains(&format!("::{command},"));
            assert!(registered, "{command} is not in the handler list");
        }
    }
}
