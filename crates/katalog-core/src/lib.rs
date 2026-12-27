pub mod archive;
pub mod backup;
pub mod catalog_export;
pub mod catalog_issues;
pub mod catalog_removal;
pub mod companion_actions;
pub mod companion_read;
pub mod companions;
pub mod db;
pub mod disk_apply;
pub mod disk_report;
pub mod disk_sync;
pub mod disk_sync_settings;
pub mod error_code;
pub mod filament_check;
pub mod gcode;
pub mod geometry;
pub mod model_trash;
pub mod obj;
pub mod preview_simplify;
pub mod printer_link;
pub mod rescan;
pub mod safe_file;
pub mod schema_versions;
pub mod slicer_report;
#[cfg(feature = "step-preview")]
pub mod step;
pub mod step_parts;
pub mod stl;
pub mod tagging;
pub mod thingiverse;
pub mod threemf;

#[cfg(test)]
pub(crate) fn unique_test_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{name}_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create test dir");
    dir
}

/// A made-up absolute path in the spelling of the system the tests run on. Tests write
/// such paths the Unix way; on Windows a path without a drive is not absolute, and code
/// that stores or compares native paths expects the native separator. Anything that does
/// not start with a single `/` (a relative path, a real path of this system) stays as it is.
#[cfg(test)]
pub(crate) fn native_test_path(path: &str) -> String {
    if cfg!(windows) && path.starts_with('/') && !path.starts_with("//") {
        format!("C:{}", path.replace('/', "\\"))
    } else {
        path.to_owned()
    }
}

/// `base` followed by the `/`-separated `tail`, exactly as written. `Path::join` cannot
/// build a path with `.` or `..` in it on Windows when `base` is a verbatim path
/// (`\\?\C:\...`, which is what `canonicalize` returns there): it resolves them
/// while joining.
#[cfg(test)]
pub(crate) fn join_unresolved(base: &std::path::Path, tail: &str) -> std::path::PathBuf {
    let mut path = base.as_os_str().to_owned();
    for part in tail.split('/') {
        path.push(std::path::MAIN_SEPARATOR_STR);
        path.push(part);
    }
    path.into()
}

pub mod read;
pub mod root_guard;

pub mod write;

pub mod catalog_restore;
pub mod date_rename;
pub mod file_move;
pub mod file_rename;
pub mod folder_create;
pub mod folder_move;
pub mod folder_trash;
pub mod import;

pub mod fs_portable;

#[cfg(unix)]
pub mod upload_fs;

#[cfg(target_os = "linux")]
pub mod fsops;

pub mod ui_settings;
