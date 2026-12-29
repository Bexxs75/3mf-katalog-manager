use super::*;
use katalog_core::backup::RemovalBackupError;
use katalog_core::catalog_removal;
use tauri::Manager;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderRemovalSummary {
    name: String,
    subfolder_count: i64,
    model_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRemovalCount {
    model_count: i64,
    folder_count: i64,
    /// The models that went to the trash with the folder (empty for a reset), for "Undo".
    file_ids: Vec<String>,
    /// The backup taken before the removal (large removals only).
    #[serde(skip_serializing_if = "Option::is_none")]
    backup_path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFilesRemoval {
    removed: usize,
    /// The backup taken before the removal (large removals only).
    #[serde(skip_serializing_if = "Option::is_none")]
    backup_path: Option<String>,
}

pub(super) fn parse_id(id: &str) -> CmdResult<i64> {
    id.parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| CmdError::coded(ErrorCode::InvalidCatalogId))
}

/// "1 Modell", "3 Modelle": the log is read by people, so it gets the singular too.
fn models_text(count: i64) -> String {
    format!("{count} {}", if count == 1 { "Modell" } else { "Modelle" })
}

fn folders_text(count: i64) -> String {
    format!("{count} Ordner")
}

fn removal_log_line(result: &CatalogRemovalCount) -> String {
    format!("{} und {} aus dem Katalog entfernt", models_text(result.model_count), folders_text(result.folder_count))
}

pub(super) fn remove_files_with_conn(conn: &Connection, file_ids: Vec<String>) -> CmdResult<usize> {
    let ids = file_ids
        .iter()
        .map(|id| parse_id(id))
        .collect::<CmdResult<Vec<_>>>()?;
    let removed = catalog_removal::remove_files(conn, &ids)?;
    log::info!(target: "catalog", "{} aus dem Katalog entfernt", models_text(removed as i64));
    Ok(removed)
}

pub(super) fn folder_summary_with_conn(
    conn: &Connection,
    folder_id: &str,
) -> CmdResult<FolderRemovalSummary> {
    let s = catalog_removal::folder_summary(conn, parse_id(folder_id)?)?;
    Ok(FolderRemovalSummary {
        name: s.name,
        subfolder_count: s.subfolder_count,
        model_count: s.model_count,
    })
}

pub(super) fn remove_folder_with_conn(
    conn: &Connection,
    folder_id: &str,
) -> CmdResult<CatalogRemovalCount> {
    let result = count_of(catalog_removal::remove_folder(conn, parse_id(folder_id)?)?);
    log::info!(target: "catalog", "{}", removal_log_line(&result));
    Ok(result)
}

pub(super) fn reset_with_conn(conn: &Connection) -> CmdResult<CatalogRemovalCount> {
    let result = count_of(catalog_removal::reset(conn)?);
    log::info!(target: "catalog", "Katalog zurückgesetzt: {}, {}", models_text(result.model_count), folders_text(result.folder_count));
    Ok(result)
}

fn count_of(c: catalog_removal::CatalogRemovalCount) -> CatalogRemovalCount {
    CatalogRemovalCount { model_count: c.model_count, folder_count: c.folder_count, file_ids: c.file_ids.iter().map(ToString::to_string).collect(), backup_path: None }
}

/// A removal of models sends them to the trash without a trash copy (undoable for 7 days), but the
/// catalog reset deletes for good. From
/// `REMOVAL_BACKUP_THRESHOLD` models on, the whole catalog is backed up first, next to the
/// database (`data_dir`), in the format the settings can restore. Without a backup nothing is
/// removed: the error ends the command before the first row is touched.
fn backup_before_removal(
    conn: &Connection,
    data_dir: &Path,
    model_count: usize,
) -> CmdResult<Option<String>> {
    if model_count < katalog_core::backup::REMOVAL_BACKUP_THRESHOLD {
        return Ok(None);
    }
    write_removal_backup(conn, data_dir, model_count).map(Some)
}

/// The backup itself, whatever the size of the removal.
fn write_removal_backup(conn: &Connection, data_dir: &Path, model_count: usize) -> CmdResult<String> {
    let written = katalog_core::ui_settings::backup(data_dir)
        .map_err(|code| RemovalBackupError::Failed(code.as_str().to_string()))
        .and_then(|settings| {
            katalog_core::backup::create_before_removal(
                conn,
                &data_dir.join(db::BACKUP_DIR_NAME),
                &settings,
            )
        });
    match written {
        Ok(path) => {
            log::info!(target: "backup", "Sicherung vor dem Entfernen von {}: {}", models_text(model_count as i64), path.display());
            Ok(path.to_string_lossy().into_owned())
        }
        Err(error) => {
            log::error!(target: "backup", "Sicherung vor dem Entfernen fehlgeschlagen, nichts entfernt: {error}");
            Err(match error {
                RemovalBackupError::TooLarge => CmdError::coded(ErrorCode::RemovalBackupTooLarge),
                RemovalBackupError::Failed(reason) => {
                    CmdError::coded_with(ErrorCode::RemovalBackupFailed, [reason])
                }
            })
        }
    }
}

/// The catalog reset behind the backup step. Unlike a removal of models it always backs up, however small the
/// catalog is: a reset also takes tags, collections, bundles and the catalog location, and it is final. The command
/// does this itself, so it does not depend on what the front end did before.
pub(super) fn reset_guarded(conn: &Connection, data_dir: &Path) -> CmdResult<CatalogRemovalCount> {
    let model_count = conn
        .query_row("SELECT COUNT(*) FROM files WHERE deleted_at IS NULL", [], |row| row.get::<_, i64>(0))
        .map_err(katalog_core::db::error::DbError::from)?;
    let backup_path = write_removal_backup(conn, data_dir, usize::try_from(model_count).unwrap_or(0))?;
    Ok(CatalogRemovalCount {
        backup_path: Some(backup_path),
        ..reset_with_conn(conn)?
    })
}

/// `remove_files_with_conn` behind the backup step.
pub(super) fn remove_files_guarded(
    conn: &Connection,
    data_dir: &Path,
    file_ids: Vec<String>,
) -> CmdResult<CatalogFilesRemoval> {
    let distinct: std::collections::HashSet<&str> = file_ids.iter().map(String::as_str).collect();
    let backup_path = backup_before_removal(conn, data_dir, distinct.len())?;
    let removed = remove_files_with_conn(conn, file_ids)?;
    Ok(CatalogFilesRemoval {
        removed,
        backup_path,
    })
}

/// `remove_folder_with_conn` behind the backup step; the folder's models (subfolders included) count.
pub(super) fn remove_folder_guarded(
    conn: &Connection,
    data_dir: &Path,
    folder_id: &str,
) -> CmdResult<CatalogRemovalCount> {
    let model_count = catalog_removal::folder_summary(conn, parse_id(folder_id)?)?.model_count;
    let backup_path =
        backup_before_removal(conn, data_dir, usize::try_from(model_count).unwrap_or(0))?;
    Ok(CatalogRemovalCount {
        backup_path,
        ..remove_folder_with_conn(conn, folder_id)?
    })
}

/// What `remove_unreachable_files` took out of the catalog.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreachableRemoval {
    file_ids: Vec<String>,
    /// The backup taken before the removal (large removals only).
    #[serde(skip_serializing_if = "Option::is_none")]
    backup_path: Option<String>,
}

/// The confirmed way out after a delete was refused because the storage is unreachable or looks
/// unmounted: of the given models, the active ones whose file cannot be seen right now leave the
/// catalog exactly like "remove from catalog" (trash without a file copy, undoable). Database
/// only, no file or folder is touched. A model whose file is there (again) is skipped, so a share
/// that came back in between keeps its entries and its files.
pub(super) fn remove_unreachable_guarded(
    conn: &Connection,
    data_dir: &Path,
    file_ids: Vec<String>,
) -> CmdResult<UnreachableRemoval> {
    let mut gone = Vec::new();
    for id in &file_ids {
        let file = db::get_file(conn, parse_id(id)?).map_err(|e| e.to_string())?;
        if file.is_some_and(|f| f.deleted_at.is_none() && std::fs::metadata(&f.path).is_err())
            && !gone.contains(id)
        {
            gone.push(id.clone());
        }
    }
    let backup_path = if gone.is_empty() {
        None
    } else {
        remove_files_guarded(conn, data_dir, gone.clone())?.backup_path
    };
    Ok(UnreachableRemoval { file_ids: gone, backup_path })
}

fn data_dir_of(state: &AppState) -> CmdResult<PathBuf> {
    state
        .db_path
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| CmdError::coded_with(ErrorCode::RemovalBackupFailed, ["no data folder"]))
}

#[tauri::command]
pub async fn remove_files_from_catalog(
    app: tauri::AppHandle,
    file_ids: Vec<String>,
) -> CmdResult<CatalogFilesRemoval> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _catalog_share = state.import_jobs.gate.exclusive()?;
        let data_dir = data_dir_of(&state)?;
        let conn = lock_db(&state)?;
        remove_files_guarded(&conn, &data_dir, file_ids)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remove_unreachable_files(
    app: tauri::AppHandle,
    file_ids: Vec<String>,
) -> CmdResult<UnreachableRemoval> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _catalog_share = state.import_jobs.gate.exclusive()?;
        let data_dir = data_dir_of(&state)?;
        let conn = lock_db(&state)?;
        remove_unreachable_guarded(&conn, &data_dir, file_ids)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn folder_removal_summary(
    app: tauri::AppHandle,
    folder_id: String,
) -> CmdResult<FolderRemovalSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = lock_db(&state)?;
        folder_summary_with_conn(&conn, &folder_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remove_folder_from_catalog(
    app: tauri::AppHandle,
    folder_id: String,
) -> CmdResult<CatalogRemovalCount> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _catalog_share = state.import_jobs.gate.exclusive()?;
        let data_dir = data_dir_of(&state)?;
        let conn = lock_db(&state)?;
        remove_folder_guarded(&conn, &data_dir, &folder_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn reset_catalog(app: tauri::AppHandle) -> CmdResult<CatalogRemovalCount> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _catalog_share = state.import_jobs.gate.exclusive()?;
        let data_dir = data_dir_of(&state)?;
        let conn = lock_db(&state)?;
        let result = reset_guarded(&conn, &data_dir)?;
        app.state::<ApprovedTargets>().clear();
        app.state::<ApprovedCatalogParents>().clear();
        // Handles and approvals of the splitter belong to the catalog that is gone now.
        if let Some(splitter) = app.try_state::<crate::commands::SplitterState>() {
            splitter.catalog_changed();
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_says_one_model_in_the_singular() {
        assert_eq!(models_text(1), "1 Modell");
        assert_eq!(models_text(0), "0 Modelle");
        assert_eq!(models_text(25), "25 Modelle");
        let one = CatalogRemovalCount { model_count: 1, folder_count: 1, file_ids: vec![], backup_path: None };
        assert_eq!(removal_log_line(&one), "1 Modell und 1 Ordner aus dem Katalog entfernt");
    }

    /// 0.21.1 dropped these entries on "delete"; 0.21.2 refuses and offers this removal instead.
    #[test]
    fn a_refused_delete_can_be_finished_as_a_catalog_only_removal() {
        let tmp = unique_test_dir("unreachable-removal");
        let (root, lone, trash) = (tmp.join("root"), tmp.join("lone"), tmp.join("trash"));
        for dir in [&root, &lone, &trash] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let conn = db::connect_in_memory().unwrap();
        let root_id =
            db::insert_folder_with_parent(&conn, "root", None, &root.to_string_lossy()).unwrap();
        let model = |path: PathBuf, folder| {
            std::fs::write(&path, b"model").unwrap();
            db::test_insert_minimal_file(&conn, &path.to_string_lossy(), folder).unwrap()
        };
        let (a, b) = (model(root.join("a.stl"), Some(root_id)), model(root.join("b.stl"), Some(root_id)));
        let outside = model(lone.join("c.stl"), None);
        let kept = model(tmp.join("kept.stl"), None);
        let delete = |id: i64| {
            let file = db::get_file(&conn, id).unwrap().unwrap();
            trash::delete_file_with_conn(&conn, &file, id, &trash)
        };
        let active = |id: i64| db::get_file(&conn, id).unwrap().unwrap().deleted_at.is_none();
        // (b) a local catalog root emptied by hand, (a) the folder of a model outside every root is gone.
        std::fs::remove_file(root.join("a.stl")).unwrap();
        std::fs::remove_file(root.join("b.stl")).unwrap();
        std::fs::remove_dir_all(&lone).unwrap();
        assert_eq!(delete(a).unwrap_err().message, "catalogRootNotMounted");
        let refused = delete(outside).unwrap_err();
        assert_eq!(refused.message, "storageOffline");
        assert_eq!(refused.params, [lone.to_string_lossy()]);
        assert!(active(a) && active(outside));

        // The "share" of `b` comes back between the refusal and the confirmation: it keeps entry and file.
        std::fs::write(root.join("b.stl"), b"back").unwrap();
        let ids = [a, b, outside, kept, a].map(|id| id.to_string()).to_vec();
        let removed = remove_unreachable_guarded(&conn, &tmp, ids).unwrap();
        assert_eq!(removed.file_ids, [a.to_string(), outside.to_string()]);
        assert!(!active(a) && !active(outside) && active(b) && active(kept));
        for id in [a, outside] {
            assert_eq!(db::get_file(&conn, id).unwrap().unwrap().trash_path, None);
        }
        assert_eq!(std::fs::read(root.join("b.stl")).unwrap(), b"back");
        assert_eq!(std::fs::read(tmp.join("kept.stl")).unwrap(), b"model");
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 0);

        // (a) a whole top-level catalog folder deleted outside the app.
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(delete(b).unwrap_err().message, "storageOffline");
        let removed = remove_unreachable_guarded(&conn, &tmp, vec![b.to_string()]).unwrap();
        assert_eq!(removed.file_ids, [b.to_string()]);
        assert!(!root.exists() && !active(b));
        // Nothing left to remove is not an error, and an entry in the trash is never touched.
        let again = remove_unreachable_guarded(&conn, &tmp, vec![b.to_string()]).unwrap();
        assert!(again.file_ids.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Folder delete of a top-level catalog folder that was deleted outside the app: the models are
    /// reported as refused, the confirmed removal takes them, and a second run takes the folder rows.
    #[test]
    fn a_folder_deleted_outside_the_app_leaves_the_catalog_after_the_confirmation() {
        let tmp = unique_test_dir("unreachable-folder");
        let (top, trash) = (tmp.join("top"), tmp.join("trash"));
        std::fs::create_dir_all(top.join("sub")).unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        let conn = db::connect_in_memory().unwrap();
        let folder = |name: &str, parent, path: &Path| {
            db::insert_folder_with_parent(&conn, name, parent, &path.to_string_lossy()).unwrap()
        };
        let top_id = folder("top", None, &top);
        let sub_id = folder("sub", Some(top_id), &top.join("sub"));
        let model = |path: PathBuf, folder| {
            std::fs::write(&path, b"model").unwrap();
            db::test_insert_minimal_file(&conn, &path.to_string_lossy(), Some(folder)).unwrap()
        };
        let ids = [model(top.join("a.stl"), top_id), model(top.join("sub").join("b.stl"), sub_id)];
        std::fs::remove_dir_all(&top).unwrap();
        let run = || folder_trash::trash_folder_result_for_test(&conn, top_id, &trash, &[]).unwrap();
        let first = run();
        let failed = first["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 2, "{first}");
        assert!(failed.iter().all(|f| f["reason"] == "storageOffline"), "{first}");
        assert_eq!(first["removedFolderCount"], 0);
        let refused = failed.iter().map(|f| f["fileId"].as_str().unwrap().to_string()).collect();
        let removed = remove_unreachable_guarded(&conn, &tmp, refused).unwrap();
        assert_eq!(removed.file_ids, ids.map(|id| id.to_string()));
        let second = run();
        assert_eq!(second["failed"].as_array().unwrap().len(), 0, "{second}");
        assert_eq!(second["removedFolderCount"], 2, "{second}");
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn fixture() -> (Connection, i64, i64, i64, i64) {
        let conn = db::connect_in_memory().unwrap();
        assert!(conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get::<_, bool>(0))
            .unwrap());
        let root = db::insert_folder(&conn, "root").unwrap();
        let child =
            db::insert_folder_with_parent(&conn, "child", Some(root), "/catalog/child").unwrap();
        let active =
            db::test_insert_minimal_file(&conn, "/catalog/child/a.stl", Some(child)).unwrap();
        let trash =
            db::test_insert_minimal_file(&conn, "/catalog/child/b.stl", Some(child)).unwrap();
        db::soft_delete_file(&conn, trash, Some("/trash/b.stl"), "today").unwrap();
        (conn, root, child, active, trash)
    }

    fn related_rows(conn: &Connection, active: i64, trash: i64) {
        conn.execute_batch("INSERT INTO tags VALUES (1, 'tag', 100);
            INSERT INTO collections VALUES (1, 'collection', 'today');
            INSERT INTO printers (id, name) VALUES (1, 'printer');
            INSERT INTO filament_spools (id, material, diameter_mm, original_weight_g, remaining_weight_g, created_at)
                VALUES (1, 'PLA', 1.75, 1000, 900, 'today');
            INSERT INTO printer_connections (printer_id, kind, address, connected_since) VALUES (1, 'moonraker', 'localhost', 1);
            INSERT INTO registered_slicers (name, executable_path, is_auto_detected) VALUES ('slicer', '/slicer', 0);").unwrap();
        for id in [active, trash] {
            conn.execute("INSERT INTO file_tags VALUES (?1, 1)", [id])
                .unwrap();
            conn.execute("INSERT INTO collection_files VALUES (1, ?1, 0)", [id])
                .unwrap();
            conn.execute(
                "INSERT INTO file_metadata VALUES (?1, 'key', 'value')",
                [id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO file_materials (file_id, name) VALUES (?1, 'PLA')",
                [id],
            )
            .unwrap();
            conn.execute("INSERT INTO print_log (file_id, printed_at, created_at) VALUES (?1, 'today', 'today')", [id]).unwrap();
            conn.execute("INSERT INTO file_print_info (file_id, reader_version, read_at, slice_state, settings_state) VALUES (?1, 1, 'today', 'no_slice_data', 'read')", [id]).unwrap();
            conn.execute(
                "INSERT INTO file_print_plates (file_id, plate_index) VALUES (?1, 1)",
                [id],
            )
            .unwrap();
        }
        conn.execute(
            "UPDATE files SET queue_position = 1 WHERE id = ?1",
            [active],
        )
        .unwrap();
        conn.execute("INSERT INTO printer_jobs (printer_id, remote_id, file_name, outcome, raw_status, ended_at, print_duration_s, used_mm, booked_file_id, booked_spool_id) VALUES (1, 'remote', 'a.stl', 'completed', 'complete', 1, 2, 3, ?1, 1)", [active]).unwrap();
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn removals_keep_bundles_in_step_with_their_files() {
        for mode in ["files", "folder", "reset"] {
            let (conn, root, _child, active, _trash) = fixture();
            let other_folder = db::insert_folder(&conn, "other").unwrap();
            let kept =
                db::test_insert_minimal_file(&conn, "/catalog/other/c.stl", Some(other_folder))
                    .unwrap();
            let kept_too =
                db::test_insert_minimal_file(&conn, "/catalog/other/d.stl", Some(other_folder))
                    .unwrap();
            // One bundle of the file that goes and one that stays whole; the trashed file is a member too.
            let pair = db::bundles::create_bundle(
                &conn,
                "Pair",
                db::bundles::BundleKind::Parts,
                &[active, kept],
                "t",
            )
            .unwrap();
            let member_to_trash =
                db::test_insert_minimal_file(&conn, "/catalog/other/e.stl", Some(other_folder))
                    .unwrap();
            let pair_with_trash = db::bundles::create_bundle(
                &conn,
                "Trash",
                db::bundles::BundleKind::Variants,
                &[member_to_trash, kept_too],
                "t",
            )
            .unwrap();
            db::soft_delete_file(&conn, member_to_trash, Some("/trash/e.stl"), "today").unwrap();
            match mode {
                "files" => {
                    remove_files_with_conn(&conn, vec![active.to_string()]).unwrap();
                }
                "folder" => {
                    remove_folder_with_conn(&conn, &root.to_string()).unwrap();
                }
                _ => {
                    reset_with_conn(&conn).unwrap();
                }
            }
            let left = db::bundles::get_bundle(&conn, pair).unwrap();
            if mode == "reset" {
                assert!(left.is_none(), "{mode}: a reset removes every bundle");
            } else {
                assert_eq!(left.map(|b| b.members.len()), Some(2), "{mode}: a removed member only goes to the trash and stays in its bundle");
            }
            let trash_bundle = db::bundles::get_bundle(&conn, pair_with_trash).unwrap();
            if mode == "reset" {
                assert!(
                    trash_bundle.is_none(),
                    "{mode}: a reset removes every bundle"
                );
                assert_eq!(count(&conn, "bundle_members"), 0);
            } else {
                assert!(
                    trash_bundle.is_some(),
                    "{mode}: a trashed member keeps its bundle"
                );
            }
        }
    }

    #[test]
    fn all_removals_preserve_disk_bytes_and_related_data_consistency() {
        for mode in ["files", "folder", "reset"] {
            let (conn, root, child, active, trash) = fixture();
            related_rows(&conn, active, trash);
            let dir = unique_test_dir(&format!("catalog_remove_{mode}"));
            let subdir = dir.join("child");
            std::fs::create_dir_all(&subdir).unwrap();
            let disk_file = subdir.join("a.stl");
            let unrelated = subdir.join("not-imported.txt");
            let trash_file = dir.join("trashed.stl");
            for path in [&disk_file, &unrelated, &trash_file] {
                std::fs::write(path, b"unchanged bytes").unwrap();
            }
            conn.execute(
                "UPDATE folders SET path = ?1 WHERE id = ?2",
                rusqlite::params![subdir.to_str().unwrap(), child],
            )
            .unwrap();
            conn.execute(
                "UPDATE files SET path = ?1 WHERE id = ?2",
                rusqlite::params![disk_file.to_str().unwrap(), active],
            )
            .unwrap();
            conn.execute(
                "UPDATE files SET trash_path = ?1 WHERE id = ?2",
                rusqlite::params![trash_file.to_str().unwrap(), trash],
            )
            .unwrap();
            match mode {
                "files" => {
                    remove_files_with_conn(&conn, vec![active.to_string()]).unwrap();
                }
                "folder" => {
                    remove_folder_with_conn(&conn, &root.to_string()).unwrap();
                }
                _ => {
                    reset_with_conn(&conn).unwrap();
                }
            }
            assert!(subdir.is_dir());
            for path in [&disk_file, &unrelated, &trash_file] {
                assert_eq!(std::fs::read(path).unwrap(), b"unchanged bytes");
            }
            // A removal keeps the print data of both rows (the removed one only went to the trash);
            // only the reset drops the removed file's rows for good.
            for table in ["file_metadata", "file_materials", "print_log", "file_print_info", "file_print_plates"] {
                assert_eq!(count(&conn, table), if mode == "reset" { 1 } else { 2 }, "{mode}: {table}");
            }
            for table in ["file_tags", "collection_files"] {
                assert_eq!(count(&conn, table), if mode == "reset" { 0 } else { 2 }, "{mode}: {table}");
            }
            for table in ["tags", "collections"] {
                assert_eq!(count(&conn, table), if mode == "reset" { 0 } else { 1 }, "{mode}: {table}");
            }
            for table in [
                "filament_spools",
                "printers",
                "printer_connections",
                "printer_jobs",
                "registered_slicers",
            ] {
                assert_eq!(count(&conn, table), 1, "{mode}: {table}");
            }
            // The job stays booked on the removed model (it is only in the trash); the reset detaches it.
            assert_eq!(
                conn.query_row("SELECT booked_file_id FROM printer_jobs", [], |r| r
                    .get::<_, Option<i64>>(0))
                    .unwrap(),
                if mode == "reset" { None } else { Some(active) }
            );
            assert_eq!(
                conn.query_row("SELECT booked_spool_id FROM printer_jobs", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                1
            );
            assert_eq!(conn.query_row("SELECT COUNT(*) FROM files WHERE deleted_at IS NULL AND queue_position IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
                0
            );
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn database_failure_rolls_back_folder_removal_and_reset() {
        for reset in [false, true] {
            let (conn, root, _, active, _) = fixture();
            conn.execute_batch("CREATE TRIGGER reject_folder_delete BEFORE DELETE ON folders BEGIN SELECT RAISE(ABORT, 'test failure'); END;").unwrap();
            let result = if reset {
                reset_with_conn(&conn)
            } else {
                remove_folder_with_conn(&conn, &root.to_string())
            };
            assert!(result.is_err());
            assert!(db::get_file(&conn, active).unwrap().is_some_and(|file| file.deleted_at.is_none()));
            assert_eq!(count(&conn, "folders"), 2);
        }
    }

    #[test]
    fn cleared_approvals_no_longer_allow_old_targets() {
        let targets = ApprovedTargets::default();
        let conn = db::connect_in_memory().unwrap();
        let path = Path::new("/old-target");
        targets.approve(path);
        assert!(target_is_approved(&conn, &targets, path));
        targets.clear();
        assert!(!target_is_approved(&conn, &targets, path));
    }

    #[test]
    fn removal_is_atomic_and_rejects_unknown_invalid_and_trashed_ids() {
        let (conn, _, _, active, trash) = fixture();
        for bad in ["invalid".into(), "9999".into(), trash.to_string()] {
            let error = remove_files_with_conn(&conn, vec![active.to_string(), bad]).unwrap_err();
            assert!(error.expected);
            assert!(db::get_file(&conn, active).unwrap().is_some());
        }
        assert_eq!(
            remove_files_with_conn(&conn, vec![active.to_string(), active.to_string()]).unwrap(),
            1
        );
        // Only marked: the row is in the trash without a trash copy.
        let removed = db::get_file(&conn, active).unwrap().unwrap();
        assert!(removed.deleted_at.is_some() && removed.trash_path.is_none());
        assert!(db::get_file(&conn, trash).unwrap().is_some());
    }

    #[test]
    fn recursive_summary_and_removal_preserve_trash_and_original_path() {
        let (conn, root, _, active, trash) = fixture();
        let summary = folder_summary_with_conn(&conn, &root.to_string()).unwrap();
        assert_eq!((summary.subfolder_count, summary.model_count), (1, 1));
        assert_eq!(summary.name, "root");
        let removed = remove_folder_with_conn(&conn, &root.to_string()).unwrap();
        assert_eq!(removed.file_ids, vec![active.to_string()]);
        assert!(db::get_file(&conn, active).unwrap().is_some_and(|file| file.deleted_at.is_some() && file.trash_path.is_none()));
        let file = db::get_file(&conn, trash).unwrap().unwrap();
        assert_eq!(file.folder_id, None);
        assert_eq!(file.path, "/catalog/child/b.stl");
        assert_eq!(file.trash_path.as_deref(), Some("/trash/b.stl"));
        db::restore_file(&conn, trash, None).unwrap();
        assert!(db::get_file(&conn, trash)
            .unwrap()
            .unwrap()
            .deleted_at
            .is_none());
        assert!(db::list_folders(&conn).unwrap().is_empty());
    }

    #[test]
    fn storage_location_and_its_ancestors_cannot_be_removed() {
        let (conn, root, child, active, _) = fixture();
        db::printer_link::set_setting(&conn, "catalog_base_dir", "/catalog/child").unwrap();
        for id in [root, child] {
            assert!(
                remove_folder_with_conn(&conn, &id.to_string())
                    .unwrap_err()
                    .expected
            );
        }
        assert!(db::get_file(&conn, active).unwrap().is_some_and(|file| file.deleted_at.is_none()));
    }

    #[test]
    fn reset_detaches_jobs_even_when_the_booked_model_is_in_trash() {
        let (conn, _, _, active, trash) = fixture();
        related_rows(&conn, active, trash);
        conn.execute("UPDATE printer_jobs SET booked_file_id = ?1", [trash])
            .unwrap();
        reset_with_conn(&conn).unwrap();
        assert_eq!(
            conn.query_row("SELECT booked_file_id FROM printer_jobs", [], |r| r
                .get::<_, Option<i64>>(0))
                .unwrap(),
            None
        );
        assert_eq!(count(&conn, "printer_jobs"), 1);
        assert!(db::get_file(&conn, trash)
            .unwrap()
            .unwrap()
            .deleted_at
            .is_some());
    }

    #[test]
    fn reset_removes_catalog_but_keeps_trash_and_other_settings() {
        let (conn, _, _, active, trash) = fixture();
        db::printer_link::set_setting(&conn, "catalog_base_dir", "/catalog").unwrap();
        db::printer_link::set_setting(&conn, "keep", "yes").unwrap();
        let result = reset_with_conn(&conn).unwrap();
        assert_eq!((result.model_count, result.folder_count), (1, 2));
        assert!(db::get_file(&conn, active).unwrap().is_none());
        assert_eq!(db::get_file(&conn, trash).unwrap().unwrap().folder_id, None);
        assert_eq!(
            db::printer_link::get_setting(&conn, "catalog_base_dir").unwrap(),
            None
        );
        assert_eq!(
            db::printer_link::get_setting(&conn, "keep")
                .unwrap()
                .as_deref(),
            Some("yes")
        );
    }

    fn file_count(conn: &Connection) -> i64 {
        count(conn, "files")
    }

    #[test]
    fn file_removal_rejects_unknown_and_trashed_ids_without_deleting_anything() {
        let (conn, _root, _child, active, trash) = fixture();
        for bad in [trash, 9999] {
            let err = remove_files_with_conn(&conn, vec![active.to_string(), bad.to_string()])
                .unwrap_err();
            assert!(err.is(ErrorCode::ModelNotFoundOrTrashed, &[]), "{bad}");
            assert_eq!(
                file_count(&conn),
                2,
                "the valid id must survive a rejected batch"
            );
        }
        for bad in ["0", "-3", "abc", ""] {
            let err = remove_files_with_conn(&conn, vec![bad.to_string()]).unwrap_err();
            assert!(err.is(ErrorCode::InvalidCatalogId, &[]), "{bad:?}");
        }
        assert_eq!(file_count(&conn), 2);
    }

    #[test]
    fn file_removal_counts_duplicates_once_and_accepts_more_than_two_hundred_ids() {
        let (conn, _root, child, active, _trash) = fixture();
        assert_eq!(
            remove_files_with_conn(&conn, vec![active.to_string(), active.to_string()]).unwrap(),
            1
        );
        assert_eq!(remove_files_with_conn(&conn, vec![]).unwrap(), 0);
        // The desktop command has no batch limit; select-all on a large catalog relies on it.
        let ids: Vec<String> = (0..250)
            .map(|i| {
                db::test_insert_minimal_file(
                    &conn,
                    &format!("/catalog/child/bulk{i}.stl"),
                    Some(child),
                )
                .unwrap()
                .to_string()
            })
            .collect();
        assert_eq!(remove_files_with_conn(&conn, ids).unwrap(), 250);
        assert_eq!(file_count(&conn), 252, "all rows stay (active ones are only marked)");
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM files WHERE deleted_at IS NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn file_removal_keeps_tags_and_the_data_of_the_row_it_only_marks() {
        let (conn, _root, _child, active, trash) = fixture();
        related_rows(&conn, active, trash);
        db::companions::insert_companion(
            &conn,
            active,
            "p.png",
            "/catalog/child/p.png",
            "image",
            None,
            "now",
        )
        .unwrap();
        remove_files_with_conn(&conn, vec![active.to_string()]).unwrap();
        assert_eq!(count(&conn, "tags"), 1);
        assert_eq!(count(&conn, "companion_files"), 1, "the companion rows stay with the row");
        // Both rows keep their tag links.
        assert_eq!(count(&conn, "file_tags"), 2);
        assert_eq!(file_count(&conn), 2);
    }
}

#[cfg(test)]
mod companion_tests {
    use super::*;

    #[test]
    fn removing_from_the_catalog_keeps_the_companion_rows_with_the_marked_row_and_leaves_the_files() {
        let dir = unique_test_dir("catalog_remove_companions");
        let conn = db::connect_in_memory().unwrap();
        let model_path = dir.join("Foo.3mf");
        std::fs::write(&model_path, b"model").unwrap();
        let id = db::test_insert_minimal_file(&conn, &model_path.to_string_lossy(), None).unwrap();
        let extras = dir.join("Foo_extras");
        std::fs::create_dir(&extras).unwrap();
        let companion = extras.join("pic.png");
        std::fs::write(&companion, b"\x89PNG\r\n\x1a\n").unwrap();
        db::companions::insert_companion(
            &conn,
            id,
            "pic.png",
            &companion.to_string_lossy(),
            "image",
            None,
            "now",
        )
        .unwrap();

        remove_files_with_conn(&conn, vec![id.to_string()]).unwrap();

        let rows: i64 = conn.query_row("SELECT COUNT(*) FROM companion_files", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1, "the rows stay with the model entry in the trash");
        assert!(companion.is_file() && model_path.is_file(), "nothing on disk is deleted");
    }

    #[test]
    fn reset_and_folder_removal_keep_the_companion_files_on_disk_too() {
        for mode in ["folder", "reset"] {
            let dir = unique_test_dir(&format!("catalog_remove_companions_{mode}"));
            let conn = db::connect_in_memory().unwrap();
            let folder =
                db::insert_folder_with_parent(&conn, "f", None, &dir.to_string_lossy()).unwrap();
            let model_path = dir.join("Foo.3mf");
            std::fs::write(&model_path, b"model").unwrap();
            let id =
                db::test_insert_minimal_file(&conn, &model_path.to_string_lossy(), Some(folder))
                    .unwrap();
            let companion = dir.join("Foo_extras").join("pic.png");
            std::fs::create_dir(companion.parent().unwrap()).unwrap();
            std::fs::write(&companion, b"\x89PNG\r\n\x1a\n").unwrap();
            db::companions::insert_companion(&conn, id, "pic.png", &companion.to_string_lossy(), "image", None, "now").unwrap();
            if mode == "folder" { remove_folder_with_conn(&conn, &folder.to_string()).unwrap(); } else { reset_with_conn(&conn).unwrap(); }
            let rows: i64 = conn.query_row("SELECT COUNT(*) FROM companion_files", [], |r| r.get(0)).unwrap();
            assert_eq!(rows, if mode == "folder" { 1 } else { 0 }, "{mode}");
            assert!(companion.is_file(), "{mode}");
        }
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;
    use katalog_core::backup::REMOVAL_BACKUP_THRESHOLD;

    struct World {
        dir: PathBuf,
        conn: Connection,
        folder: i64,
        ids: Vec<String>,
    }
    impl Drop for World {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    impl World {
        /// A data folder and a catalog with one folder holding `models` tagged models.
        fn new(name: &str, models: usize) -> Self {
            let dir = unique_test_dir(name);
            std::fs::create_dir_all(&dir).unwrap();
            let conn = db::connect_in_memory().unwrap();
            let folder = db::insert_folder_with_parent(&conn, "f", None, "/catalog/f").unwrap();
            let ids = (0..models)
                .map(|n| {
                    let id = db::test_insert_minimal_file(
                        &conn,
                        &format!("/catalog/f/m{n}.stl"),
                        Some(folder),
                    )
                    .unwrap();
                    db::add_tag_to_file(&conn, id, "wichtig").unwrap();
                    id.to_string()
                })
                .collect();
            Self {
                dir,
                conn,
                folder,
                ids,
            }
        }
        fn backups(&self) -> Vec<PathBuf> {
            let mut found: Vec<PathBuf> = std::fs::read_dir(self.dir.join(db::BACKUP_DIR_NAME))
                .map(|entries| entries.map(|e| e.unwrap().path()).collect())
                .unwrap_or_default();
            found.sort();
            found
        }
        fn active(&self) -> i64 {
            self.conn
                .query_row(
                    "SELECT COUNT(*) FROM files WHERE deleted_at IS NULL",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        }
        /// Models and tag links inside a backup archive.
        fn archived(&self, archive: &Path) -> (i64, i64) {
            let (db_bytes, _settings) = katalog_core::catalog_restore::read_catalog_archive(
                std::fs::File::open(archive).unwrap(),
            )
            .unwrap();
            let copy = self.dir.join("restored-copy.db");
            std::fs::write(&copy, db_bytes).unwrap();
            let conn = Connection::open(&copy).unwrap();
            let count = |table: &str| {
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                    .unwrap()
            };
            (count("files"), count("file_tags"))
        }
    }

    #[test]
    fn removing_many_models_backs_the_catalog_up_first_and_names_the_archive() {
        let w = World::new("removal_backup_files", REMOVAL_BACKUP_THRESHOLD);
        let result = remove_files_guarded(&w.conn, &w.dir, w.ids.clone()).unwrap();
        assert_eq!(result.removed, REMOVAL_BACKUP_THRESHOLD);
        assert_eq!(w.active(), 0);
        let backups = w.backups();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            result.backup_path.as_deref(),
            Some(&*backups[0].to_string_lossy())
        );
        let name = backups[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            name.starts_with("Katalog-Sicherung_") && name.ends_with("_vor-Entfernen.zip"),
            "{name}"
        );
        let all = REMOVAL_BACKUP_THRESHOLD as i64;
        assert_eq!(
            w.archived(&backups[0]),
            (all, all),
            "the archive holds the catalog as it was before the removal"
        );
    }

    #[test]
    fn a_reset_always_backs_the_catalog_up_first_and_names_the_archive() {
        let w = World::new("reset_backup", 2);
        let result = reset_guarded(&w.conn, &w.dir).unwrap();
        assert_eq!(w.active(), 0);
        let backups = w.backups();
        assert_eq!(backups.len(), 1, "even a small catalog is backed up");
        assert_eq!(result.backup_path.as_deref(), Some(&*backups[0].to_string_lossy()));
        assert_eq!(w.archived(&backups[0]), (2, 2), "the archive holds the catalog as it was before the reset");
    }

    #[test]
    fn a_reset_with_a_failed_backup_empties_nothing() {
        let w = World::new("reset_backup_fails", 2);
        std::fs::write(w.dir.join(db::BACKUP_DIR_NAME), b"in the way").unwrap();
        let error = reset_guarded(&w.conn, &w.dir).unwrap_err();
        assert_eq!(error.message, "removalBackupFailed");
        assert!(error.expected);
        assert_eq!(w.active(), 2, "no backup, no reset");
        assert_eq!(w.conn.query_row("SELECT COUNT(*) FROM folders", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(w.conn.query_row("SELECT COUNT(*) FROM tags", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn removing_fewer_models_takes_no_backup() {
        let w = World::new("removal_backup_below", REMOVAL_BACKUP_THRESHOLD - 1);
        let result = remove_files_guarded(&w.conn, &w.dir, w.ids.clone()).unwrap();
        assert_eq!(result.removed, REMOVAL_BACKUP_THRESHOLD - 1);
        assert!(result.backup_path.is_none());
        assert!(w.backups().is_empty());
        assert_eq!(w.active(), 0);
    }

    #[test]
    fn a_failed_backup_removes_nothing_and_says_why() {
        let w = World::new("removal_backup_fails", REMOVAL_BACKUP_THRESHOLD);
        // The backup folder cannot be created: a file sits in its place.
        std::fs::write(w.dir.join(db::BACKUP_DIR_NAME), b"in the way").unwrap();
        let error = remove_files_guarded(&w.conn, &w.dir, w.ids.clone()).unwrap_err();
        assert_eq!(error.message, "removalBackupFailed");
        assert!(error.expected);
        assert_eq!(
            error.params.len(),
            1,
            "the reason travels as data: {error:?}"
        );
        assert_eq!(
            w.active(),
            REMOVAL_BACKUP_THRESHOLD as i64,
            "no backup, no removal"
        );
        let error = remove_folder_guarded(&w.conn, &w.dir, &w.folder.to_string()).unwrap_err();
        assert_eq!(error.message, "removalBackupFailed");
        assert_eq!(w.active(), REMOVAL_BACKUP_THRESHOLD as i64);
        assert_eq!(
            w.conn
                .query_row("SELECT COUNT(*) FROM folders", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn removing_a_folder_counts_its_models_for_the_backup() {
        let w = World::new("removal_backup_folder", REMOVAL_BACKUP_THRESHOLD);
        let result = remove_folder_guarded(&w.conn, &w.dir, &w.folder.to_string()).unwrap();
        assert_eq!(
            (result.model_count, result.folder_count),
            (REMOVAL_BACKUP_THRESHOLD as i64, 1)
        );
        let backups = w.backups();
        assert_eq!(
            result.backup_path.as_deref(),
            Some(&*backups[0].to_string_lossy())
        );
        assert_eq!(w.archived(&backups[0]).0, REMOVAL_BACKUP_THRESHOLD as i64);

        let small = World::new("removal_backup_folder_small", REMOVAL_BACKUP_THRESHOLD - 1);
        let result =
            remove_folder_guarded(&small.conn, &small.dir, &small.folder.to_string()).unwrap();
        assert!(result.backup_path.is_none() && small.backups().is_empty());
    }

    #[test]
    fn only_the_newest_three_removal_backups_stay_and_other_files_are_left_alone() {
        let w = World::new("removal_backup_rotation", 0);
        let backup_dir = w.dir.join(db::BACKUP_DIR_NAME);
        std::fs::create_dir_all(&backup_dir).unwrap();
        let foreign = [
            "Katalog-Sicherung_2026-01-01_1200_vor-Update_0.18.0_auf_0.19.0.db",
            "notes.zip",
        ];
        for name in foreign {
            std::fs::write(backup_dir.join(name), b"keep").unwrap();
        }
        let mut written = Vec::new();
        for _ in 0..5 {
            written.push(
                katalog_core::backup::create_before_removal(&w.conn, &backup_dir, "{}").unwrap(),
            );
            // File times order the archives; give each its own.
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let left = w.backups();
        for name in foreign {
            assert!(left.contains(&backup_dir.join(name)), "{name} must stay");
        }
        let mut kept: Vec<&PathBuf> = written[2..].iter().collect();
        kept.sort();
        let mut removal: Vec<&PathBuf> = left
            .iter()
            .filter(|p| p.to_string_lossy().contains("_vor-Entfernen"))
            .collect();
        removal.sort();
        assert_eq!(
            removal, kept,
            "the three newest stay, each under its own name"
        );
    }
}
