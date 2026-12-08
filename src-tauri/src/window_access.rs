//! Which window may call which app command.
//!
//! The settings window runs the same front end as the main window, and Tauri's capabilities only restrict
//! plugin and core calls, not the app's own commands. So the app commands are restricted here, in one place:
//! every call passes `allows` before it reaches its command (see the wrapper around `generate_handler!` in `lib.rs`).
//! The settings window gets an explicit list of what the settings panel needs; the main window keeps everything.

use crate::settings_window::SETTINGS_LABEL;

/// The app commands the settings window may call: its own window calls, and the settings panel's reads and writes.
/// Not in here on purpose: everything that changes files or the catalog's contents (delete, trash, import, rename,
/// move, bundles, collections, printers, spools), starting a slicer, and `open_settings_window` (main window only).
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
    "list_registered_slicers", "pick_and_register_slicer", "scan_installed_slicers", "register_existing_catalog_base_dir",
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
    "get_slicer_report_setup", "set_slicer_report_enabled", "send_slicer_test_report", "list_slicer_reports", "resolve_slicer_report",
    "get_thingiverse_settings", "set_thingiverse_enabled", "test_thingiverse_token", "remove_thingiverse_token",
    // Optional picture packs (installed into the app's data folder, never into the catalog) and their credits.
    "list_image_packs", "list_available_image_packs", "install_image_pack", "remove_image_pack", "image_pack_image",
    // AI access switch of the splitter.
    "splitter_ai_status", "splitter_ai_set_enabled",
    // Diagnostics and bug report.
    "get_verbose_logging", "set_verbose_logging", "get_data_paths", "open_data_folder", "open_log_folder",
    "get_bug_report_info", "get_bug_report_url", "preview_log_export", "save_log_export", "open_bug_report_form",
];

/// True when the window with this label may call the command. Only the settings window is restricted:
/// the main window is unchanged, and there is no third window.
pub(crate) fn allows(window_label: &str, command: &str) -> bool {
    window_label != SETTINGS_LABEL || SETTINGS_WINDOW_COMMANDS.contains(&command)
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
            "remove_files_from_catalog", "start_import", "start_dropped_import", "import_files", "import_folder", "extract_archives",
            "rename_file", "move_files_to_folder", "apply_date_rename", "apply_catalog_disk_sync", "open_in_slicer",
            "delete_printer", "delete_filament_spool", "dissolve_bundle", "open_settings_window", "start_file_drag", "restore_files",
            "", "plugin:dialog|open",
        ] {
            assert!(!allows(SETTINGS_LABEL, command), "{command:?}");
        }
    }

    #[test]
    fn the_main_window_keeps_every_command() {
        for command in ["delete_files", "reset_catalog", "open_settings_window", "get_ui_settings", "anything_else"] {
            assert!(allows("main", command), "{command}");
        }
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
