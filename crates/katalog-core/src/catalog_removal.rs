//! Removal of catalog records (files, a folder subtree, the whole catalog). Database only:
//! files on disk are never touched. The SQL is the desktop app's; the web write API builds on
//! the same functions. No file-system access, so the module compiles on every platform.
//!
//! "Remove from catalog" of models and folders is reversible (issue #104): the row is only
//! marked with `deleted_at` and keeps an empty `trash_path`, which is the state the trash
//! already knows for a model whose file was unreachable. Tags, collections, print log and bundle
//! membership stay on the row; `restore_files` brings it back, the 7-day clean-up and "delete
//! permanently" only ever drop the row (there is no trash copy of the file). The catalog reset
//! stays final.
use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension};

use crate::db::{self, error::DbError, FOLDER_SUBTREE_CTE};
use crate::error_code::ErrorCode;
use crate::import::file_names::SETTING_CATALOG_BASE_DIR;

/// `app_settings` key prefix: the path of the folder a removal took a model out of (the root of the
/// removed subtree), kept per model so that "Undo" can rebuild the hierarchy even where no catalog
/// ancestor or base directory exists any more (a top-level folder outside the catalog base).
/// A key per model, because the `folder_trash_origin` table keeps no further columns.
const FOLDER_REMOVAL_ROOT_PREFIX: &str = "folder_removal_root:";

fn removal_root_key(file_id: i64) -> String {
    format!("{FOLDER_REMOVAL_ROOT_PREFIX}{file_id}")
}

/// The removed folder root remembered for this model, if any.
pub fn folder_removal_root(conn: &Connection, file_id: i64) -> Result<Option<std::path::PathBuf>, DbError> {
    Ok(db::printer_link::get_setting(conn, &removal_root_key(file_id))?.map(std::path::PathBuf::from))
}

/// Forgets the remembered root once the model's folder rows are back.
pub fn clear_folder_removal_root(conn: &Connection, file_id: i64) -> Result<(), DbError> {
    conn.execute("DELETE FROM app_settings WHERE key = ?1", [removal_root_key(file_id)])?;
    Ok(())
}

/// What a folder removal would take along.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRemovalSummary {
    pub name: String,
    pub subfolder_count: i64,
    pub model_count: i64,
}

/// What a folder removal or a reset took away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRemovalCount {
    pub model_count: i64,
    pub folder_count: i64,
    /// The models a folder removal sent to the trash, so the caller can offer "Undo". Empty for a reset.
    pub file_ids: Vec<i64>,
}

/// The body of a files removal, for a caller that already holds a transaction: every id must be
/// an active (not trashed) model, otherwise nothing is removed. The models go to the trash without
/// a trash copy (see the module text). Returns the number of distinct ids.
pub fn remove_files_in(tx: &Connection, ids: &[i64]) -> Result<usize, DbError> {
    let ids: BTreeSet<i64> = ids.iter().copied().collect();
    for id in &ids {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE id = ?1 AND deleted_at IS NULL)",
            [id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(DbError::coded(ErrorCode::ModelNotFoundOrTrashed));
        }
    }
    let deleted_at = chrono::Utc::now().to_rfc3339();
    for id in &ids {
        db::soft_delete_file(tx, *id, None, &deleted_at)?;
    }
    Ok(ids.len())
}

/// Removes the given models from the catalog in one transaction.
pub fn remove_files(conn: &Connection, ids: &[i64]) -> Result<usize, DbError> {
    let tx = conn.unchecked_transaction()?;
    let removed = remove_files_in(&tx, ids)?;
    tx.commit()?;
    Ok(removed)
}

pub fn folder_summary(conn: &Connection, folder_id: i64) -> Result<FolderRemovalSummary, DbError> {
    let name = conn
        .query_row("SELECT name FROM folders WHERE id = ?1", [folder_id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| DbError::coded(ErrorCode::FolderNotFound))?;
    let subfolder_count = conn.query_row(
        &format!("{FOLDER_SUBTREE_CTE} SELECT COUNT(*) - 1 FROM subtree"),
        [folder_id],
        |r| r.get(0),
    )?;
    let model_count = conn.query_row(
        &format!("{FOLDER_SUBTREE_CTE} SELECT COUNT(*) FROM files WHERE folder_id IN (SELECT id FROM subtree) AND deleted_at IS NULL"),
        [folder_id],
        |r| r.get(0),
    )?;
    Ok(FolderRemovalSummary {
        name,
        subfolder_count,
        model_count,
    })
}

/// The model side of a folder removal, shared by the desktop command and the web file operation:
/// the models go to the trash without a trash copy, are marked as sent there by a folder removal,
/// and remember the removed folder root. Nothing else about them changes.
pub fn mark_folder_removed(tx: &Connection, file_ids: &[i64], root: Option<&str>, deleted_at: &str) -> Result<(), DbError> {
    // Roots of models that are gone for good (purged or deleted) are not needed any more.
    tx.execute(
        "DELETE FROM app_settings WHERE key LIKE ?1 AND CAST(substr(key, ?2) AS INTEGER) NOT IN (SELECT id FROM files)",
        rusqlite::params![format!("{FOLDER_REMOVAL_ROOT_PREFIX}%"), FOLDER_REMOVAL_ROOT_PREFIX.len() as i64 + 1],
    )?;
    for id in file_ids {
        db::soft_delete_file(tx, *id, None, deleted_at)?;
        tx.execute("INSERT OR IGNORE INTO folder_trash_origin (file_id) VALUES (?1)", [id])?;
        if let Some(root) = root {
            db::printer_link::set_setting(tx, &removal_root_key(*id), root)?;
        }
    }
    Ok(())
}

/// Removes a folder and its subfolders from the catalog; their active models go to the trash
/// (reversible, no trash copy) and remember that a folder removal sent them there, so a restore
/// rebuilds the folder rows like after a folder trash. Refused when the subtree contains the
/// catalog base directory.
pub fn remove_folder(conn: &Connection, folder_id: i64) -> Result<CatalogRemovalCount, DbError> {
    let tx = conn.unchecked_transaction()?;
    let summary = folder_summary(&tx, folder_id)?;
    // Protect ancestors too: cascading their removal must not bypass the base-directory guard.
    let contains_base: bool = tx.query_row(
        &format!("{FOLDER_SUBTREE_CTE} SELECT EXISTS(SELECT 1 FROM folders WHERE id IN (SELECT id FROM subtree) AND path = (SELECT value FROM app_settings WHERE key = ?2))"),
        rusqlite::params![folder_id, SETTING_CATALOG_BASE_DIR],
        |r| r.get(0),
    )?;
    if contains_base {
        return Err(DbError::coded(ErrorCode::CatalogBaseDirProtected));
    }
    let file_ids: Vec<i64> = {
        let mut stmt = tx.prepare(&format!("{FOLDER_SUBTREE_CTE} SELECT id FROM files WHERE folder_id IN (SELECT id FROM subtree) AND deleted_at IS NULL ORDER BY id"))?;
        let rows = stmt.query_map([folder_id], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let deleted_at = chrono::Utc::now().to_rfc3339();
    let root: Option<String> = tx.query_row("SELECT path FROM folders WHERE id = ?1", [folder_id], |r| r.get(0)).optional()?;
    mark_folder_removed(&tx, &file_ids, root.as_deref(), &deleted_at)?;
    tx.execute("DELETE FROM folders WHERE id = ?1", [folder_id])?;
    tx.commit()?;
    Ok(CatalogRemovalCount { model_count: summary.model_count, folder_count: summary.subfolder_count + 1, file_ids })
}

/// Empties the catalog: models, folders, tags, collections, bundles and the base directory setting.
pub fn reset(conn: &Connection) -> Result<CatalogRemovalCount, DbError> {
    let tx = conn.unchecked_transaction()?;
    let folder_count = tx.query_row("SELECT COUNT(*) FROM folders", [], |r| r.get(0))?;
    let model_count = tx.execute("DELETE FROM files WHERE deleted_at IS NULL", [])? as i64;
    // Reset detaches the retained job history from the catalog, including trash entries.
    tx.execute("UPDATE printer_jobs SET booked_file_id = NULL", [])?;
    tx.execute("DELETE FROM folders", [])?;
    tx.execute("DELETE FROM tags", [])?;
    tx.execute("DELETE FROM collections", [])?;
    db::bundles::clear_bundles(&tx)?;
    tx.execute(
        "DELETE FROM app_settings WHERE key = ?1",
        [SETTING_CATALOG_BASE_DIR],
    )?;
    tx.commit()?;
    Ok(CatalogRemovalCount { model_count, folder_count, file_ids: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_trash::{self, StdModelTrashFs};
    use crate::unique_test_dir;
    use std::path::{Path, PathBuf};

    struct World {
        conn: Connection,
        dir: PathBuf,
        file: PathBuf,
        id: i64,
        other: i64,
        folder: i64,
    }

    /// A catalog base with one folder and two models whose files really exist; the first has a tag,
    /// a collection, a print log entry and shares a bundle with the second.
    fn world(name: &str) -> World {
        let dir = unique_test_dir(name);
        let base = dir.join("catalog");
        let sub = base.join("Teile");
        std::fs::create_dir_all(&sub).unwrap();
        let conn = db::connect_in_memory().unwrap();
        db::printer_link::set_setting(&conn, SETTING_CATALOG_BASE_DIR, &base.to_string_lossy()).unwrap();
        let base_id = db::insert_folder_with_parent(&conn, "catalog", None, &base.to_string_lossy()).unwrap();
        let folder = db::insert_folder_with_parent(&conn, "Teile", Some(base_id), &sub.to_string_lossy()).unwrap();
        let file = sub.join("a.stl");
        let second = sub.join("b.stl");
        std::fs::write(&file, b"bytes of a").unwrap();
        std::fs::write(&second, b"bytes of b").unwrap();
        let id = db::test_insert_minimal_file(&conn, &file.to_string_lossy(), Some(folder)).unwrap();
        let other = db::test_insert_minimal_file(&conn, &second.to_string_lossy(), Some(folder)).unwrap();
        db::add_tag_to_file(&conn, id, "keepme").unwrap();
        conn.execute_batch("INSERT INTO collections VALUES (1, 'c', 'today');").unwrap();
        conn.execute("INSERT INTO collection_files VALUES (1, ?1, 0)", [id]).unwrap();
        conn.execute("INSERT INTO print_log (file_id, printed_at, created_at) VALUES (?1, 'today', 'today')", [id]).unwrap();
        db::bundles::create_bundle(&conn, "Pair", db::bundles::BundleKind::Parts, &[id, other], "t").unwrap();
        World { conn, dir, file, id, other, folder }
    }

    fn count(conn: &Connection, sql: &str, id: i64) -> i64 {
        conn.query_row(sql, [id], |r| r.get(0)).unwrap()
    }

    fn assert_data_intact(w: &World) {
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM file_tags WHERE file_id = ?1", w.id), 1);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM collection_files WHERE file_id = ?1", w.id), 1);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM print_log WHERE file_id = ?1", w.id), 1);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM bundle_members WHERE file_id = ?1", w.id), 1);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM bundles WHERE 1 = ?1", 1), 1);
    }

    #[test]
    fn removing_a_model_only_marks_the_row_and_keeps_data_and_file() {
        let w = world("catalog_removal_marks");
        assert_eq!(remove_files(&w.conn, &[w.id, w.id]).unwrap(), 1);
        let row = db::get_file(&w.conn, w.id).unwrap().unwrap();
        assert!(row.deleted_at.is_some());
        assert!(row.trash_path.is_none(), "there is no trash copy");
        assert_data_intact(&w);
        assert_eq!(std::fs::read(&w.file).unwrap(), b"bytes of a");
        // It is listed in the trash, and it says its file is still on disk.
        let listed = crate::read::list_trash(&w.conn).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].kept_on_disk);
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    #[test]
    fn restoring_a_removed_model_brings_back_everything() {
        let w = world("catalog_removal_restore");
        remove_files(&w.conn, &[w.id]).unwrap();
        let results = model_trash::restore_files(&StdModelTrashFs, &w.conn, vec![w.id.to_string()], &[]);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, "restored");
        let row = db::get_file(&w.conn, w.id).unwrap().unwrap();
        assert!(row.deleted_at.is_none() && row.trash_path.is_none());
        assert_eq!(row.folder_id, Some(w.folder));
        assert_data_intact(&w);
        assert_eq!(std::fs::read(&w.file).unwrap(), b"bytes of a");
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    #[test]
    fn the_seven_day_clean_up_drops_only_the_row_never_the_file() {
        let w = world("catalog_removal_purge");
        remove_files(&w.conn, &[w.id]).unwrap();
        let trash_dir = w.dir.join("trash");
        // Not yet 7 days: stays.
        model_trash::purge_expired_trash(&StdModelTrashFs, &w.conn, &trash_dir, chrono::Utc::now() + chrono::Duration::days(6));
        assert!(db::get_file(&w.conn, w.id).unwrap().is_some());
        model_trash::purge_expired_trash(&StdModelTrashFs, &w.conn, &trash_dir, chrono::Utc::now() + chrono::Duration::days(8));
        assert!(db::get_file(&w.conn, w.id).unwrap().is_none(), "the row is gone");
        assert_eq!(std::fs::read(&w.file).unwrap(), b"bytes of a", "the file is not");
        assert!(db::get_file(&w.conn, w.other).unwrap().is_some());
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    #[test]
    fn deleting_permanently_and_emptying_the_trash_keep_the_file_of_a_removed_model() {
        let w = world("catalog_removal_permanent");
        remove_files(&w.conn, &[w.id, w.other]).unwrap();
        let trash_dir = w.dir.join("trash");
        model_trash::delete_file_permanently(&StdModelTrashFs, &w.conn, w.id, &trash_dir).unwrap();
        assert!(db::get_file(&w.conn, w.id).unwrap().is_none());
        assert!(w.file.exists());
        model_trash::empty_trash(&StdModelTrashFs, &w.conn, &trash_dir).unwrap();
        assert!(db::get_file(&w.conn, w.other).unwrap().is_none());
        assert!(Path::new(&w.file).with_file_name("b.stl").exists());
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    #[test]
    fn removing_a_folder_sends_its_models_to_the_trash_and_a_restore_rebuilds_the_folder() {
        let w = world("catalog_removal_folder");
        let removed = remove_folder(&w.conn, w.folder).unwrap();
        assert_eq!(removed.model_count, 2);
        assert_eq!(removed.file_ids, vec![w.id, w.other]);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM folders WHERE id = ?1", w.folder), 0);
        let row = db::get_file(&w.conn, w.id).unwrap().unwrap();
        assert!(row.deleted_at.is_some() && row.trash_path.is_none());
        assert_eq!(row.folder_id, None);
        assert_data_intact(&w);
        assert!(w.file.exists());

        let ids = vec![w.id.to_string(), w.other.to_string()];
        let results = model_trash::restore_files(&StdModelTrashFs, &w.conn, ids, &[]);
        assert!(results.iter().all(|r| r.status == "restored"), "{results:?}");
        let restored = db::get_file(&w.conn, w.id).unwrap().unwrap();
        let folder = restored.folder_id.expect("the folder row is rebuilt below the catalog base");
        assert_eq!(db::get_file(&w.conn, w.other).unwrap().unwrap().folder_id, Some(folder));
        let path: String = w.conn.query_row("SELECT path FROM folders WHERE id = ?1", [folder], |r| r.get(0)).unwrap();
        assert_eq!(Path::new(&path), w.file.parent().unwrap());
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM folder_trash_origin WHERE file_id = ?1", w.id), 0);
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    #[test]
    fn the_catalog_reset_stays_final() {
        let w = world("catalog_removal_reset");
        reset(&w.conn).unwrap();
        assert!(db::get_file(&w.conn, w.id).unwrap().is_none());
        assert!(w.file.exists());
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    // Counter-check: a model that was trashed the usual way (with a trash copy) still restores from there.
    #[test]
    fn a_normally_trashed_model_is_not_marked_as_kept_on_disk() {
        let w = world("catalog_removal_normal_trash");
        let trash_dir = w.dir.join("trash");
        std::fs::create_dir_all(&trash_dir).unwrap();
        let file = db::get_file(&w.conn, w.id).unwrap().unwrap();
        model_trash::delete_file(&StdModelTrashFs, &w.conn, &file, w.id, &trash_dir).unwrap();
        let listed = crate::read::list_trash(&w.conn).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].kept_on_disk);
        assert!(!w.file.exists(), "the file moved into the trash");
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    /// A top-level catalog folder `Top` outside the catalog base, with `Top/Sub` (a model), `Top/Leer` (empty)
    /// and a model right in `Top`. `base` = the catalog base setting points somewhere else.
    struct Outside {
        conn: Connection,
        dir: PathBuf,
        top: i64,
        deep: i64,
        in_sub: i64,
        in_top: i64,
    }
    fn outside(name: &str, base: bool) -> Outside {
        let dir = unique_test_dir(name);
        let top_dir = dir.join("extern/Top");
        let sub = top_dir.join("Sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(top_dir.join("Leer")).unwrap();
        let conn = db::connect_in_memory().unwrap();
        if base {
            let b = dir.join("catalog");
            std::fs::create_dir_all(&b).unwrap();
            db::printer_link::set_setting(&conn, SETTING_CATALOG_BASE_DIR, &b.to_string_lossy()).unwrap();
            db::insert_folder_with_parent(&conn, "catalog", None, &b.to_string_lossy()).unwrap();
        }
        let top = db::insert_folder_with_parent(&conn, "Top", None, &top_dir.to_string_lossy()).unwrap();
        let deep = db::insert_folder_with_parent(&conn, "Sub", Some(top), &sub.to_string_lossy()).unwrap();
        db::insert_folder_with_parent(&conn, "Leer", Some(top), &top_dir.join("Leer").to_string_lossy()).unwrap();
        std::fs::write(sub.join("s.stl"), b"s").unwrap();
        std::fs::write(top_dir.join("t.stl"), b"t").unwrap();
        let in_sub = db::test_insert_minimal_file(&conn, &sub.join("s.stl").to_string_lossy(), Some(deep)).unwrap();
        let in_top = db::test_insert_minimal_file(&conn, &top_dir.join("t.stl").to_string_lossy(), Some(top)).unwrap();
        Outside { conn, dir, top, deep, in_sub, in_top }
    }
    fn parent_path(conn: &Connection, folder: i64) -> (String, Option<String>) {
        conn.query_row(
            "SELECT f.path, p.path FROM folders f LEFT JOIN folders p ON p.id = f.parent_id WHERE f.id = ?1",
            [folder],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn r200_04_top_level_folder_outside_the_base_comes_back_with_its_hierarchy() {
        for base in [true, false] {
            let w = outside(&format!("r200_04_outside_{base}"), base);
            remove_folder(&w.conn, w.top).unwrap();
            let ids = vec![w.in_sub.to_string(), w.in_top.to_string()];
            let results = model_trash::restore_files(&StdModelTrashFs, &w.conn, ids, &[]);
            assert!(results.iter().all(|r| r.status == "restored"), "{results:?}");
            let sub_row = db::get_file(&w.conn, w.in_sub).unwrap().unwrap();
            let top_row = db::get_file(&w.conn, w.in_top).unwrap().unwrap();
            let (sub_path, sub_parent) = parent_path(&w.conn, sub_row.folder_id.expect("model has its folder again"));
            let top_id = top_row.folder_id.expect("model in the root has its folder again");
            let (top_path, top_parent) = parent_path(&w.conn, top_id);
            assert!(sub_path.ends_with("Sub") && top_path.ends_with("Top"), "{sub_path} {top_path}");
            assert_eq!(sub_parent.as_deref(), Some(top_path.as_str()));
            assert_eq!(top_parent, None, "the root is a top-level folder again");
            // The empty subfolder had no model that could bring it back.
            assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM folders WHERE path LIKE '%Leer' AND 1 = ?1", 1), 0);
            // Markers and remembered roots are gone after the relink.
            assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM folder_trash_origin WHERE 1 = ?1", 1), 0);
            assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM app_settings WHERE key LIKE 'folder_removal_root:%' AND 1 = ?1", 1), 0);
            std::fs::remove_dir_all(w.dir).unwrap();
        }
    }

    #[test]
    fn r200_04_a_marker_from_an_older_build_without_root_still_relinks_the_models_directory() {
        let w = outside("r200_04_legacy", false);
        remove_folder(&w.conn, w.top).unwrap();
        w.conn.execute("DELETE FROM app_settings WHERE key LIKE 'folder_removal_root:%'", []).unwrap();
        let results = model_trash::restore_files(&StdModelTrashFs, &w.conn, vec![w.in_sub.to_string()], &[]);
        assert_eq!(results[0].status, "restored");
        let folder = db::get_file(&w.conn, w.in_sub).unwrap().unwrap().folder_id.expect("folder rebuilt");
        let (path, parent) = parent_path(&w.conn, folder);
        assert!(path.ends_with("Sub"));
        assert_eq!(parent, None);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM folder_trash_origin WHERE file_id = ?1", w.in_sub), 0);
        std::fs::remove_dir_all(w.dir).unwrap();
    }

    // Counter-check: a model removed alone (no folder removal) never brings a folder row back.
    #[test]
    fn r200_04_gegenprobe_a_single_removed_model_does_not_recreate_folders() {
        let w = outside("r200_04_single", false);
        remove_files(&w.conn, &[w.in_sub]).unwrap();
        w.conn.execute("DELETE FROM folders WHERE id = ?1", [w.deep]).unwrap();
        model_trash::restore_files(&StdModelTrashFs, &w.conn, vec![w.in_sub.to_string()], &[]);
        assert_eq!(count(&w.conn, "SELECT COUNT(*) FROM folders WHERE path LIKE '%Sub' AND 1 = ?1", 1), 0);
        std::fs::remove_dir_all(w.dir).unwrap();
    }
}
