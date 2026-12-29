mod disk_sync;

// Only for looking something up: the answer can be given up on, because nothing is written.
// A kernel filesystem call can outlive the dialog; it stays on the blocking thread.
async fn storage_task<T, E>(work: impl FnOnce() -> Result<T, E> + Send + 'static) -> Result<T, E>
where
    T: Send + 'static,
    E: Send + From<CmdError> + From<String> + 'static,
{
    storage_task_with_limit(std::time::Duration::from_secs(60), work).await
}

async fn storage_task_with_limit<T, E>(
    limit: std::time::Duration,
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E>
where
    T: Send + 'static,
    E: Send + From<CmdError> + From<String> + 'static,
{
    tokio::time::timeout(limit, tauri::async_runtime::spawn_blocking(work))
        .await
        .map_err(|_| E::from(CmdError::coded(ErrorCode::StorageTimeout)))?
        .map_err(|e| E::from(e.to_string()))?
}

/// Told to every window: `true` while a storage job runs longer than usual, then `false`.
const STORAGE_SLOW_EVENT: &str = "storage-slow";
const STORAGE_SLOW_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// For work that writes, or that a later step builds on. It is awaited to its real end: a slow
/// drive is no failure, and a blocked call cannot be cancelled anyway. The windows only learn
/// that it takes long.
async fn storage_job<T, E>(
    app: &tauri::AppHandle,
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E>
where
    T: Send + 'static,
    E: Send + From<String> + 'static,
{
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tauri::Emitter;
    static SLOW: AtomicUsize = AtomicUsize::new(0);
    let report = |slow: bool| {
        let others = if slow {
            SLOW.fetch_add(1, Ordering::AcqRel)
        } else {
            SLOW.fetch_sub(1, Ordering::AcqRel) - 1
        };
        let _ = app.emit(STORAGE_SLOW_EVENT, slow || others > 0);
    };
    storage_job_reporting(STORAGE_SLOW_AFTER, report, work).await
}

async fn storage_job_reporting<T, E>(
    after: std::time::Duration,
    report: impl Fn(bool),
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E>
where
    T: Send + 'static,
    E: Send + From<String> + 'static,
{
    let mut job = tauri::async_runtime::spawn_blocking(work);
    let result = match tokio::time::timeout(after, &mut job).await {
        Ok(result) => result,
        Err(_) => {
            report(true);
            let result = job.await;
            report(false);
            result
        }
    };
    result.map_err(|e| E::from(e.to_string()))?
}

/// One run at a time, until the previous one has really ended.
#[derive(Debug)]
struct RunGuard(&'static std::sync::atomic::AtomicBool);
impl RunGuard {
    fn start(running: &'static std::sync::atomic::AtomicBool) -> CmdResult<Self> {
        if running.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return Err(CmdError::coded(ErrorCode::StorageBusy));
        }
        Ok(Self(running))
    }
}
impl Drop for RunGuard {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }
}

#[test]
fn a_slow_storage_job_is_announced_and_still_delivers_its_result() {
    use std::{sync::Mutex, time::Duration};
    let run = |after: u64, work: u64| {
        let told = Mutex::new(Vec::new());
        let result: CmdResult<u8> = tauri::async_runtime::block_on(storage_job_reporting(
            Duration::from_millis(after),
            |slow| told.lock().unwrap().push(slow),
            move || {
                std::thread::sleep(Duration::from_millis(work));
                Ok(7)
            },
        ));
        (result.unwrap(), told.into_inner().unwrap())
    };
    assert_eq!(run(20, 200), (7, vec![true, false]));
    assert_eq!(run(10_000, 0), (7, vec![]));
}

#[test]
fn a_second_run_is_refused_until_the_first_has_ended() {
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let first = RunGuard::start(&RUNNING).unwrap();
    assert_eq!(
        RunGuard::start(&RUNNING).unwrap_err().message,
        "storageBusy"
    );
    drop(first);
    assert!(RunGuard::start(&RUNNING).is_ok());
}

#[test]
fn blocked_storage_returns_a_timeout_and_worker_can_still_clean_up() {
    use std::{sync::mpsc, time::Duration};
    let (release, blocked) = mpsc::channel();
    let (cleaned, done) = mpsc::channel();
    let result: CmdResult<()> = tauri::async_runtime::block_on(storage_task_with_limit(
        Duration::from_millis(25),
        move || {
            blocked.recv_timeout(Duration::from_secs(5)).unwrap();
            cleaned.send(()).unwrap();
            Ok(())
        },
    ));
    assert_eq!(result.unwrap_err().message, "storageTimeout");
    release.send(()).unwrap();
    done.recv_timeout(Duration::from_secs(5)).unwrap();
}

pub use disk_sync::*;
mod runtime_environment;
pub use runtime_environment::*;
mod catalog_removal;
pub use catalog_removal::*;
// Shared types and helpers of the Tauri commands; the commands themselves live
// in the submodules by topic and are re-exported here.
mod archives;
mod backup;
mod bundles;
mod collections;
mod imported_paths;
// The model trash now reaches the companion actions through the core (P7); the wrappers here
// are only used by the companion tests now (kept so those tests stay unchanged).
#[cfg_attr(not(test), allow(dead_code))]
mod companions;
mod diagnostics;
mod dropped_image;
mod error;
mod error_code;
mod external_env;
mod file_modified_backfill;
mod files;
mod fs_boundary;
pub(crate) use file_modified_backfill::backfill_file_modified_at;
mod date_rename;
mod import_jobs;
mod import_rename;
pub use import_jobs::*;
mod addons;
mod close_behavior;
mod filament;
mod image_packs;
mod file_drag;
mod folder_trash;
mod folders;
mod linux_menu;
mod open_requests;
mod print_technology;
mod printer_link;
mod printers;
mod rename;
mod security;
mod slicer_reports;
mod slicers;
mod source_folders;
mod splitter;
mod stl_export;
mod thingiverse;
mod trash;
mod updater;
mod upgrade_notice;

pub use addons::*;
pub use image_packs::*;
pub use archives::*;
pub use backup::*;
pub use bundles::*;
pub use close_behavior::*;
pub use collections::*;
pub use companions::*;
pub use date_rename::*;
pub use diagnostics::*;
pub use dropped_image::*;
pub use error::*;
pub use error_code::*;
pub use filament::*;
pub use file_drag::*;
pub use files::*;
pub use folder_trash::*;
pub use folders::*;
pub use import_rename::*;
pub use linux_menu::*;
pub use open_requests::*;
pub use print_technology::*;
pub use printer_link::*;
pub use printers::*;
pub use security::*;
pub use slicer_reports::*;
pub use slicers::*;
pub use source_folders::*;
pub use splitter::*;
pub use stl_export::*;
pub use thingiverse::*;
pub use trash::*;
pub use updater::*;
pub use upgrade_notice::*;

#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

use crate::db::error::DbError;
#[cfg(test)]
use crate::db::models::FileType;
#[cfg(test)]
use crate::db::models::MaterialRecord;
use crate::db::models::NewFile;
use crate::db::{self, models::FileRecord};
use crate::geometry::RenderMesh;
use crate::slicers::detect_slicers;

#[allow(unused_imports)] // Not every flow of the desktop uses each item.
use fs_boundary::{move_file_with, Fs, RealFs};

pub struct AppState {
    pub import_jobs: ImportJobs,
    pub db: Mutex<Connection>,
    pub trash_dir: std::path::PathBuf,
    pub db_path: std::path::PathBuf,
    /// Directories that must never be written to (computed once at startup). An
    /// imported backup can point `folders.path`/`files.path` anywhere, e.g. to
    /// autostart folders.
    pub sensitive_dirs: Vec<std::path::PathBuf>,
}
pub(crate) type CmdResult<T> = Result<T, CmdError>;
use katalog_core::read::to_dto;
#[allow(unused_imports)] // Preserve the shared DTO API for desktop callers.
pub use katalog_core::read::{
    BundleDto, CollectionDto, CostEstimateDto, FilamentUsageDto, FileImagesDto, FileSummaryDto,
    FolderDto, MaterialDto, ModelFileDto, PlateFilamentUsageDto, PrintLogEntryDto, SliceInfoDto,
    TagCountDto,
};
/// [`check_catalog_root`] for a catalog folder named by id; an unknown id is refused later.
fn check_folder_root(conn: &Connection, folder_id: i64) -> CmdResult<()> {
    let folders = db::list_folders(conn)?;
    match folders.iter().find(|f| f.id == folder_id) {
        Some(folder) => check_catalog_root(conn, Path::new(&folder.path)),
        None => Ok(()),
    }
}

/// Use the same top-level folders as the desktop disk sync.
fn check_catalog_root(conn: &Connection, target: &Path) -> CmdResult<()> {
    let roots = disk_sync::catalog_roots(conn)?;
    katalog_core::root_guard::unmounted_root_of(conn, &roots, target).map_err(|root| {
        CmdError::coded_with(ErrorCode::CatalogRootNotMounted, [root.to_string_lossy()])
    })
}

pub(crate) fn lock_db<'a>(
    state: &'a State<AppState>,
) -> CmdResult<std::sync::MutexGuard<'a, Connection>> {
    state.db.lock().map_err(|_| "database lock poisoned".into())
}
/// Moves a file without ever overwriting an existing target, keeping its
/// permissions and modification time (hard link first, copy as fallback; see
/// `katalog_core::import::placement::move_file`).
#[cfg(test)]
pub(crate) fn move_file(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    katalog_core::import::placement::move_file(from, to)
}
/// Second barrier next to `validate_folder_name`: checks the resolved target
/// path against sensitive system directories (config, autostart, SSH/GPG, system
/// roots). Applies wherever a path from the DB goes to
/// `fs::rename`/`fs::create_dir`, because an imported backup can inject e.g.
/// `path = ~/.config/autostart`.
///
/// The RESOLVED path is compared (`resolve_path_for_sensitivity_check`),
/// otherwise `..` or symlinks could bypass the check.
pub(crate) fn reject_if_sensitive_path(path: &Path, sensitive_dirs: &[PathBuf]) -> CmdResult<()> {
    katalog_core::import::placement::reject_if_sensitive_path(path, sensitive_dirs)
        .map_err(Into::into)
}
/// Adds the canonical spelling of each protected folder (e.g. /bin -> /usr/bin).
/// Compute once when many paths are checked.
fn expand_sensitive_dirs(sensitive_dirs: &[PathBuf]) -> Vec<PathBuf> {
    katalog_core::import::placement::expand_sensitive_dirs(sensitive_dirs)
}
fn reject_if_sensitive_path_expanded(path: &Path, expanded_dirs: &[PathBuf]) -> CmdResult<()> {
    katalog_core::import::placement::reject_if_sensitive_path_expanded(path, expanded_dirs)
        .map_err(Into::into)
}
/// Resolves a path far enough that the prefix comparison in
/// `reject_if_sensitive_path` can't be undermined by `..` components or symlinks.
/// The path need NOT exist - at many call sites it's a target still to be
/// created (new folder, move target, freshly chosen catalog base directory):
/// - if the path exists, `canonicalize` decides (resolves symlinks AND `..`);
/// - if not, every literal `..` component is rejected (it could lead out of the
///   checked subtree) and the longest existing ancestor is resolved instead,
///   with the remaining components appended literally.
fn resolve_path_for_sensitivity_check(path: &Path) -> CmdResult<PathBuf> {
    katalog_core::import::placement::resolve_path_for_sensitivity_check(path).map_err(Into::into)
}
// Only allow http(s) links: the frontend renders the URL unchanged as <a href>,
// and a "javascript:"/"data:" value would be executed on click instead of
// navigated (close to CWE-79).
fn validate_source_url(url: Option<String>) -> CmdResult<Option<String>> {
    katalog_core::write::validate_source_url(url).map_err(Into::into)
}

// Von Tests in mehreren Untermodulen gebraucht.
#[cfg(test)]
#[path = "../../../crates/katalog-core/src/test_dirs.rs"]
mod test_dirs;
#[cfg(test)]
pub(crate) use test_dirs::unique_test_dir;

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

/// Minimal `FileRecord` for tests, remaining fields with placeholders.
#[cfg(test)]
pub(crate) fn sample_file_record(
    id: i64,
    content_hash: Option<&str>,
    imported_at: &str,
) -> FileRecord {
    FileRecord {
        source_platform: None,
        source_model_id: None,
        source_profile_id: None,
        id,
        name: format!("file-{id}.3mf"),
        path: format!("/tmp/file-{id}.3mf"),
        file_type: FileType::ThreeMf,
        folder_id: None,
        origin: "local".to_string(),
        sync_status: "local-only".to_string(),
        cloud_id: None,
        file_size_bytes: 1024,
        dimensions_mm: None,
        volume_cm3: None,
        object_count: None,
        thumbnail_png: None,
        imported_at: imported_at.to_string(),
        file_modified_at: None,
        materials: Vec::new(),
        metadata: BTreeMap::new(),
        tags: Vec::new(),
        print_status: "not_printed".to_string(),
        last_viewed_at: None,
        creator: None,
        content_hash: content_hash.map(|s| s.to_string()),
        render_snapshot_png: None,
        custom_image_png: None,
        source_url: None,
        license: None,
        queue_position: None,
        favorite: false,
        plate_count: None,
        plate_dimensions_json: None,
        slice_info_json: None,
        deleted_at: None,
        trash_path: None,
        print_info: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_source_url_accepts_http_and_https() {
        assert_eq!(
            validate_source_url(Some("https://example.com/model".to_string())).unwrap(),
            Some("https://example.com/model".to_string())
        );
        assert_eq!(
            validate_source_url(Some("http://example.com".to_string())).unwrap(),
            Some("http://example.com".to_string())
        );
    }
    #[test]
    fn validate_source_url_rejects_non_http_schemes() {
        assert!(validate_source_url(Some("javascript:alert(1)".to_string())).is_err());
        assert!(validate_source_url(Some("data:text/html,<script>".to_string())).is_err());
    }
    #[test]
    fn validate_source_url_treats_none_and_blank_as_clear() {
        assert_eq!(validate_source_url(None).unwrap(), None);
        assert_eq!(validate_source_url(Some("   ".to_string())).unwrap(), None);
    }

    #[test]
    fn reject_if_sensitive_path_rejects_exact_match_and_descendants_but_not_siblings() {
        // Deliberately no "/home/..." prefix: on macOS "/home" is an automounter
        // symlink and would be resolved while canonicalizing.
        let sensitive = vec![PathBuf::from("/nonexistent-3mf-test-root/.config")];
        assert!(reject_if_sensitive_path(
            Path::new("/nonexistent-3mf-test-root/.config"),
            &sensitive
        )
        .is_err());
        assert!(reject_if_sensitive_path(
            Path::new("/nonexistent-3mf-test-root/.config/autostart"),
            &sensitive
        )
        .is_err());
        assert!(reject_if_sensitive_path(
            Path::new("/nonexistent-3mf-test-root/.config-backup"),
            &sensitive
        )
        .is_ok());
        assert!(reject_if_sensitive_path(
            Path::new("/nonexistent-3mf-test-root/3D-Drucke"),
            &sensitive
        )
        .is_ok());
    }
    #[test]
    fn reject_if_sensitive_path_rejects_parent_dir_traversal_into_sensitive_dir() {
        // Without resolving, the prefix comparison would say "no match" although the
        // path really lands in the protected directory.
        let base = unique_test_dir("reject_sensitive_traversal");
        let sensitive = base.join(".config");
        std::fs::create_dir_all(&sensitive).unwrap();
        let catalog = base.join("Modelle");
        std::fs::create_dir_all(&catalog).unwrap();

        let escaping = catalog.join("../.config/autostart");
        let result = reject_if_sensitive_path(&escaping, std::slice::from_ref(&sensitive));
        let inside = reject_if_sensitive_path(&catalog.join("Unterordner"), &[sensitive]);

        let _ = std::fs::remove_dir_all(&base);
        assert!(
            result.is_err(),
            "a path traversing into a sensitive dir must be rejected"
        );
        assert!(
            inside.is_ok(),
            "a regular new subfolder of the catalog must stay allowed: {inside:?}"
        );
    }
    #[test]
    fn reject_if_sensitive_path_rejects_symlink_into_sensitive_dir() {
        #[cfg(unix)]
        {
            let base = unique_test_dir("reject_sensitive_symlink");
            let sensitive = base.join(".config");
            std::fs::create_dir_all(&sensitive).unwrap();
            let link = base.join("harmlos");
            std::os::unix::fs::symlink(&sensitive, &link).unwrap();

            let result = reject_if_sensitive_path(&link, &[sensitive]);

            let _ = std::fs::remove_dir_all(&base);
            assert!(
                result.is_err(),
                "a symlink pointing into a sensitive dir must be rejected"
            );
        }
    }
    #[test]
    fn reject_if_sensitive_path_allows_a_not_yet_existing_fresh_catalog_dir() {
        // Most important non-regression case of canonicalization: the catalog base
        // directory chosen during setup doesn't exist yet.
        let base = unique_test_dir("reject_sensitive_fresh");
        let fresh = base.join("Neuer Katalog").join("Unterordner");
        let result =
            reject_if_sensitive_path(&fresh, &[std::env::temp_dir().join("3mf-nichts-davon")]);
        let _ = std::fs::remove_dir_all(&base);
        assert!(
            result.is_ok(),
            "a fresh, not yet created catalog dir must remain a valid choice: {result:?}"
        );
    }

    #[test]
    fn move_file_refuses_to_overwrite_an_existing_destination() {
        let dir = unique_test_dir("move_file_no_clobber");
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("source.3mf");
        let to = dir.join("dest.3mf");
        std::fs::write(&from, b"SOURCE-CONTENT").unwrap();
        std::fs::write(&to, b"EXISTING-DEST-CONTENT").unwrap();

        let result = move_file(&from, &to);

        assert_eq!(
            result
                .expect_err("move_file must refuse to overwrite an existing destination")
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            std::fs::read(&to).unwrap(),
            b"EXISTING-DEST-CONTENT",
            "destination content must be unchanged after a refused move"
        );
        assert!(
            from.exists(),
            "source must still exist after a refused move"
        );
    }
    #[test]
    fn move_file_cleans_up_a_partially_written_destination_on_copy_failure() {
        // A partial copy that failed during io::copy()/sync_all() must always be cleaned up.
        let dir = unique_test_dir("move_file_partial_copy_cleanup");
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("source.3mf");
        std::fs::write(&from, vec![0u8; 10 * 1024 * 1024]).unwrap(); // 10 MB
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&from, std::fs::Permissions::from_mode(0o000)).unwrap();
            let to = dir.join("dest.3mf");
            // The hard-link path would succeed on an unreadable file, so force
            // the copy path, where reading the source fails.
            let result = katalog_core::import::placement::move_file_by_copy(&from, &to);
            // Reset permissions so the unique_test_dir cleanup (if any) isn't blocked.
            std::fs::set_permissions(&from, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(result.is_err());
            assert!(
                !to.exists(),
                "partially written destination must be cleaned up on copy failure"
            );
            assert!(from.exists(), "source must survive a failed copy");
        }
    }
}

mod ui_settings;
pub use ui_settings::*;

// Golden-Harness (nur Tests): Szenarien gegen den Desktop-Code, Snapshot unter testdata/desktop_golden/.
#[cfg(test)]
mod folder_log_tests;
#[cfg(test)]
mod fs_fault_tests;
#[cfg(test)]
mod golden_companion_tests;
#[cfg(test)]
mod golden_folder_tests;
#[cfg(test)]
mod golden_harness;
#[cfg(test)]
mod golden_move_tests;
#[cfg(test)]
mod golden_rename_tests;
#[cfg(test)]
mod golden_tests;
#[cfg(test)]
mod golden_trash_tests;
#[cfg(test)]
mod rename_log_tests;
#[cfg(test)]
mod restore_files_tests;
#[cfg(test)]
mod test_log;
