use crate::{db, model_trash::ModelTrashFs};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct TrashedModel {
    pub path: String,
    pub name: String,
    pub trash_path: String,
    pub deleted_at: String,
    pub file_size_bytes: i64,
    pub content_hash: Option<String>,
    pub companions: Vec<TrashedCompanion>,
}
#[derive(Clone)]
pub struct TrashedCompanion {
    pub path: String,
    pub trash_path: String,
    pub size_bytes: Option<i64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CarryOverReport {
    pub relinked: usize,
    pub restored: usize,
    /// Files still on disk in trash, without a new cleanup association.
    pub kept_in_trash: usize,
}

/// Snapshot the running catalog while its trash associations are still available.
pub fn collect(conn: &Connection) -> Result<Vec<TrashedModel>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, path, name, trash_path, deleted_at, file_size_bytes, content_hash
             FROM files WHERE deleted_at IS NOT NULL AND trash_path IS NOT NULL
             AND trim(trash_path) <> ''",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                TrashedModel {
                    path: row.get(1)?,
                    name: row.get(2)?,
                    trash_path: row.get(3)?,
                    deleted_at: row.get(4)?,
                    file_size_bytes: row.get(5)?,
                    content_hash: row.get(6)?,
                    companions: Vec::new(),
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    rows.map(|row| {
        let (id, mut model) = row.map_err(|e| e.to_string())?;
        model.companions = db::companions::list_trashed_with_model(conn, id, &model.deleted_at)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|row| {
                Some(TrashedCompanion {
                    path: row.path,
                    trash_path: row.trash_path.filter(|p| !p.trim().is_empty())?,
                    size_bytes: row.size_bytes,
                })
            })
            .collect();
        Ok(model)
    })
    .collect()
}

fn can_restore(
    fs: &dyn ModelTrashFs,
    trash_dir: &Path,
    source: &str,
    prefix: &str,
    original: &str,
) -> bool {
    let source = Path::new(source);
    if source.parent() != Some(trash_dir)
        || source
            .components()
            .any(|c| c == std::path::Component::ParentDir)
        || !source
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(prefix))
    {
        return false;
    }
    match fs.metadata(source) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return false,
        Err(e) => {
            log::warn!(target: "backup", "Papierkorbdatei {} nicht lesbar: {e}", source.display());
            return false;
        }
    }
    match fs.metadata(Path::new(original)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            log::warn!(target: "backup", "Ziel {original} konnte nicht geprüft werden: {e}");
            false
        }
        // restore_model uses a non-replacing alternate name for occupied model paths.
        Ok(meta) => meta.is_file() && !prefix.starts_with("companion-"),
    }
}

struct Relink {
    id: i64,
    timestamp: String,
    companions: Vec<i64>,
}

fn relink(
    conn: &Connection,
    old: &TrashedModel,
    eligible: &impl Fn(&str, &str, &str) -> bool,
) -> Result<Option<Relink>, db::error::DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, file_size_bytes, content_hash, deleted_at IS NULL AND trash_path IS NULL
         FROM files WHERE path = ?1 COLLATE BINARY LIMIT 2",
    )?;
    let mut rows = stmt.query([&old.path])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let id: i64 = row.get(0)?;
    let hash: Option<String> = row.get(3)?;
    let same_content = match (&old.content_hash, hash) {
        (Some(a), Some(b)) => *a == b,
        _ => old.name == row.get::<_, String>(1)?,
    };
    if !row.get::<_, bool>(4)?
        || row.get::<_, i64>(2)? != old.file_size_bytes
        || !same_content
        || rows.next()?.is_some()
        || !eligible(&old.trash_path, &format!("{id}-"), &old.path)
    {
        return Ok(None);
    }
    let timestamp = chrono::Utc::now().to_rfc3339();
    let active = if old.companions.is_empty() {
        Vec::new()
    } else {
        db::companions::list_active_companions(conn, id)?
    };
    db::soft_delete_file(conn, id, Some(&old.trash_path), &timestamp)?;
    let mut companions = Vec::new();
    for extra in &old.companions {
        let Some(row) = active.iter().find(|r| {
            r.path == extra.path && r.trash_path.is_none() && r.size_bytes == extra.size_bytes
        }) else {
            continue;
        };
        if !eligible(
            &extra.trash_path,
            &format!("companion-{}-", row.id),
            &extra.path,
        ) {
            continue;
        }
        match db::companions::soft_delete_companion(
            conn,
            row.id,
            Some(&extra.trash_path),
            &timestamp,
        ) {
            Ok(()) => companions.push(row.id),
            Err(e) => log::warn!(target: "backup", "Begleitdatei {} nicht zugeordnet: {e}", row.id),
        }
    }
    Ok(Some(Relink {
        id,
        timestamp,
        companions,
    }))
}

/// A separately removed attachment has no model deletion timestamp to follow.
pub struct RemovedAttachment {
    row: db::models::CompanionRecord,
    model_path: String,
}

pub fn collect_attachments(
    conn: &Connection,
) -> Result<Vec<RemovedAttachment>, db::error::DbError> {
    let mut result = Vec::new();
    let mut owner = conn.prepare("SELECT path FROM files WHERE id=?1")?;
    for row in db::companions::list_all_trashed_companions(conn)? {
        if row.trash_path.is_some() {
            let model_path = owner.query_row([row.file_id], |r| r.get(0))?;
            result.push(RemovedAttachment { row, model_path });
        }
    }
    Ok(result)
}

fn relink_attachment(
    conn: &Connection,
    old: &RemovedAttachment,
    eligible: &impl Fn(&str, &str, &str) -> bool,
) -> Result<bool, db::error::DbError> {
    let row = &old.row;
    let Some(source) = row.trash_path.as_deref() else {
        return Ok(false);
    };
    let matches: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM companion_files c JOIN files f ON f.id=c.file_id
         WHERE c.id=?1 AND c.file_id=?2 AND c.path=?3 COLLATE BINARY AND c.size_bytes IS ?4
         AND f.path=?5 COLLATE BINARY AND c.name=?6 AND c.kind=?7
         AND c.deleted_at IS NULL AND c.trash_path IS NULL AND f.deleted_at IS NULL)",
        rusqlite::params![
            row.id,
            row.file_id,
            row.path,
            row.size_bytes,
            old.model_path,
            row.name,
            row.kind
        ],
        |r| r.get(0),
    )?;
    if !matches || !eligible(source, &format!("companion-{}-", row.id), &row.path) {
        return Ok(false);
    }
    db::companions::soft_delete_companion(
        conn,
        row.id,
        Some(source),
        &chrono::Utc::now().to_rfc3339(),
    )?;
    Ok(true)
}

/// Web activation may only change the staged database. Physical moves belong
/// to the server's journalled restore operations after the exchange.
pub fn adopt(
    live: &Connection,
    staged: &Connection,
    eligible: impl Fn(&str, &str, &str) -> bool,
) -> Result<(), String> {
    for old in collect(live)? {
        relink(staged, &old, &eligible).map_err(|e| e.to_string())?;
    }
    for old in collect_attachments(live).map_err(|e| e.to_string())? {
        relink_attachment(staged, &old, &eligible).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn apply_attachments(
    fs: &dyn ModelTrashFs,
    conn: &Connection,
    before: &[RemovedAttachment],
    trash_dir: &Path,
    sensitive_dirs: &[PathBuf],
) {
    for old in before {
        let eligible = |source: &str, prefix: &str, original: &str| {
            can_restore(fs, trash_dir, source, prefix, original)
        };
        match relink_attachment(conn, old, &eligible) {
            Ok(true) => {
                if let Err(e) = crate::companion_actions::restore_companion(
                    conn,
                    fs.companions(),
                    old.row.id,
                    sensitive_dirs,
                ) {
                    log::warn!(target: "backup", "Begleitdatei {} bleibt im Papierkorb: {}", old.row.id, e.message);
                }
            }
            Ok(false) => {}
            Err(e) => log::warn!(target: "backup", "Begleitdatei nicht zugeordnet: {e}"),
        }
    }
}

/// Undo only our temporary associations. Successful restores have already cleared
/// the timestamp. A companion may have failed even when the model succeeded.
fn clear_unrestored(conn: &Connection, link: &Relink, failed: bool) {
    if failed {
        log::warn!(target: "backup", "Modell {} konnte nicht zurückgelegt werden", link.id);
        if let Err(e) = db::restore_file(conn, link.id, None) {
            log::warn!(target: "backup", "Papierkorbzuordnung für Modell {} nicht aufgehoben: {e}", link.id);
        }
    }
    for id in &link.companions {
        // restore_companion also writes path. Leave that column alone here.
        match conn.execute(
            "UPDATE companion_files SET deleted_at=NULL, trash_path=NULL
            WHERE id=?1 AND file_id=?2 AND deleted_at=?3",
            rusqlite::params![id, link.id, link.timestamp],
        ) {
            Ok(0) => {}
            Ok(_) => {
                log::warn!(target: "backup", "Begleitdatei {id} konnte nicht zurückgelegt werden")
            }
            Err(e) => {
                log::warn!(target: "backup", "Papierkorbzuordnung für Begleitdatei {id} nicht aufgehoben: {e}")
            }
        }
    }
}

/// Best-effort recovery after the replacement catalog has become active.
pub fn apply(
    fs: &dyn ModelTrashFs,
    conn: &Connection,
    before: &[TrashedModel],
    trash_dir: &Path,
    sensitive_dirs: &[PathBuf],
) -> CarryOverReport {
    let mut newest = std::collections::BTreeMap::<_, &TrashedModel>::new();
    for model in before {
        let Some(entry) = newest.get_mut(&model.path) else {
            newest.insert(&model.path, model);
            continue;
        };
        let newer = match (
            chrono::DateTime::parse_from_rfc3339(&model.deleted_at),
            chrono::DateTime::parse_from_rfc3339(&entry.deleted_at),
        ) {
            (Ok(a), Ok(b)) => a > b,
            _ => model.deleted_at > entry.deleted_at,
        };
        if newer {
            *entry = model;
        }
    }
    // One model at a time: a crash in between leaves at most the file being moved in the
    // trash with its 7-day limit, never the ones still waiting.
    let (mut relinked, mut restored) = (0, 0);
    for model in newest.into_values() {
        let link = match relink(conn, model, &|source, prefix, original| {
            can_restore(fs, trash_dir, source, prefix, original)
        }) {
            Ok(Some(link)) => link,
            Ok(None) => continue,
            Err(e) => {
                log::warn!(target: "backup", "Papierkorbzuordnung fehlgeschlagen ({}): {e}", model.path);
                continue;
            }
        };
        relinked += 1;
        let ids = vec![link.id.to_string()];
        let success = crate::model_trash::restore_files(fs, conn, ids, sensitive_dirs)
            .iter()
            .any(|r| matches!(r.status, "restored" | "renamed"));
        if success {
            restored += 1;
        }
        clear_unrestored(conn, &link, !success);
    }
    let kept = relinked - restored;
    log::info!(target: "backup", "Papierkorb nach Wiederherstellung: {relinked} zugeordnet, {restored} zurückgelegt, {kept} im Papierkorb");
    CarryOverReport {
        relinked,
        restored,
        kept_in_trash: kept,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_trash::{delete_file, StdModelTrashFs};
    use std::{fs, io::Write};

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Fixture {
        conn: Connection,
        before: Vec<TrashedModel>,
        id: i64,
        path: PathBuf,
        trash: PathBuf,
        root: Temp,
    }

    fn put(path: &Path, bytes: &[u8]) {
        crate::safe_file::create_new_private(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }

    impl Fixture {
        fn new(companion: bool) -> Self {
            let root = Temp(crate::unique_test_dir("carry_over").canonicalize().unwrap());
            let trash = root.0.join("trash");
            let dir = root.0.join("catalog/a");
            fs::create_dir_all(&trash).unwrap();
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("m.3mf");
            put(&path, b"model");
            let live = db::connect(&root.0.join("live.db")).unwrap();
            db::ensure_folder_path(&live, &dir, &dir).unwrap();
            let id = db::test_insert_minimal_file(&live, path.to_str().unwrap(), None).unwrap();
            if companion {
                let extra = dir.join("m_extras/n.txt");
                fs::create_dir_all(extra.parent().unwrap()).unwrap();
                put(&extra, b"notes");
                db::companions::insert_companion(
                    &live,
                    id,
                    "n.txt",
                    extra.to_str().unwrap(),
                    "text",
                    Some(5),
                    "2026-01-01T00:00:00Z",
                )
                .unwrap();
            }
            let backup = root.0.join("backup.db");
            live.backup(rusqlite::MAIN_DB, &backup, rusqlite::backup::NO_PROGRESS)
                .unwrap();
            let row = db::get_file(&live, id).unwrap().unwrap();
            delete_file(&StdModelTrashFs, &live, &row, id, &trash).unwrap();
            assert!(!path.exists());
            let before = collect(&live).unwrap();
            let conn = db::connect(&backup).unwrap();
            Self {
                conn,
                before,
                id,
                path,
                trash,
                root,
            }
        }

        fn run(&self) -> CarryOverReport {
            apply(&StdModelTrashFs, &self.conn, &self.before, &self.trash, &[])
        }

        fn trashed(&self) -> PathBuf {
            self.trash.join(format!("{}-m.3mf", self.id))
        }

        fn active(&self) {
            let row = db::get_file(&self.conn, self.id).unwrap().unwrap();
            assert!(row.deleted_at.is_none() && row.trash_path.is_none());
        }

        fn fail_restore(&self) {
            // Fail the folder update inside restore_model's transaction, after the move.
            // Opening the catalog assigned the folder already; without it there is an update.
            self.conn
                .execute_batch(
                    "UPDATE files SET folder_id = NULL;
                CREATE TEMP TRIGGER fail_restore BEFORE UPDATE OF folder_id ON files
                BEGIN SELECT RAISE(ABORT, 'folder unavailable'); END;",
                )
                .unwrap();
            assert_eq!(
                self.run(),
                CarryOverReport {
                    relinked: 1,
                    restored: 0,
                    kept_in_trash: 1
                }
            );
            self.active();
            assert!(!self.path.exists());
            assert_eq!(fs::read(self.trashed()).unwrap(), b"model");
        }
    }

    #[test]
    fn a_model_deleted_after_the_backup_comes_back_to_its_place() {
        let f = Fixture::new(false);
        assert_eq!(
            f.run(),
            CarryOverReport {
                relinked: 1,
                restored: 1,
                kept_in_trash: 0
            }
        );
        assert_eq!(fs::read(&f.path).unwrap(), b"model");
        assert!(!f.trashed().exists());
        f.active();
    }

    #[test]
    fn independently_removed_attachment_returns_after_backup_restore() {
        let f = Fixture::new(true);
        apply(&StdModelTrashFs, &f.conn, &f.before, &f.trash, &[]);
        let backup = f.root.0.join("active.db");
        f.conn
            .backup(rusqlite::MAIN_DB, &backup, rusqlite::backup::NO_PROGRESS)
            .unwrap();
        crate::companion_actions::remove_companion(
            &f.conn,
            StdModelTrashFs.companions(),
            1,
            &f.trash,
        )
        .unwrap();
        let removed = collect_attachments(&f.conn).unwrap();
        assert!(collect(&f.conn).unwrap().is_empty());
        let restored = db::connect(&backup).unwrap();
        apply_attachments(&StdModelTrashFs, &restored, &removed, &f.trash, &[]);
        assert_eq!(
            fs::read(f.path.with_file_name("m_extras/n.txt")).unwrap(),
            b"notes"
        );
        assert!(db::companions::get_companion(&restored, 1)
            .unwrap()
            .unwrap()
            .deleted_at
            .is_none());
    }

    #[test]
    fn the_companions_come_back_with_it() {
        let f = Fixture::new(true);
        let path = f.path.with_file_name("m_extras/n.txt");
        assert!(!path.exists());
        assert_eq!(f.run().restored, 1);
        assert_eq!(fs::read(path).unwrap(), b"notes");
        assert_eq!(
            db::companions::list_active_companions(&f.conn, f.id)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn an_occupied_original_place_is_never_touched() {
        let f = Fixture::new(false);
        put(&f.path, b"other");
        assert_eq!(f.run().restored, 1);
        assert_eq!(fs::read(&f.path).unwrap(), b"other");
        let row = db::get_file(&f.conn, f.id).unwrap().unwrap();
        assert_eq!(fs::read(row.path).unwrap(), b"model");
        assert!(!f.trashed().exists());
        f.active();
    }

    #[test]
    fn a_different_file_under_the_same_path_is_skipped() {
        let mut f = Fixture::new(false);
        f.before[0].file_size_bytes += 1;
        assert_eq!(f.run(), CarryOverReport::default());
        assert!(f.trashed().exists());
    }

    #[test]
    fn only_the_newest_deletion_can_match_even_if_an_older_copy_is_available() {
        let mut f = Fixture::new(false);
        let mut newer = f.before[0].clone();
        newer.deleted_at = "2999-01-01T00:00:00Z".into();
        newer.trash_path.push_str(".missing");
        f.before.push(newer);
        assert_eq!(f.run(), CarryOverReport::default());
        assert!(f.trashed().exists());
    }

    #[test]
    fn a_hash_mismatch_or_missing_hash_with_another_name_is_skipped() {
        let mut f = Fixture::new(false);
        db::set_content_hash(&f.conn, f.id, "backup").unwrap();
        f.before[0].content_hash = Some("different".into());
        assert_eq!(f.run(), CarryOverReport::default());
        f.before[0].content_hash = None;
        f.before[0].name = "other.3mf".into();
        assert_eq!(f.run(), CarryOverReport::default());
        assert!(f.trashed().exists());
    }

    #[test]
    fn a_trash_name_with_a_foreign_row_id_is_skipped() {
        let f = Fixture::new(false);
        f.conn.execute("UPDATE files SET id=id+1", []).unwrap();
        assert_eq!(f.run(), CarryOverReport::default());
        assert!(f.trashed().exists());
    }

    #[test]
    fn a_companion_with_a_different_size_is_left_alone() {
        let mut f = Fixture::new(true);
        f.before[0].companions[0].size_bytes = None;
        assert_eq!(f.run().restored, 1);
        assert_eq!(
            fs::read(&f.before[0].companions[0].trash_path).unwrap(),
            b"notes"
        );
        assert!(!f.path.with_file_name("m_extras/n.txt").exists());
    }

    #[test]
    fn a_parent_component_is_rejected_even_when_it_resolves_to_the_trash() {
        let mut f = Fixture::new(false);
        // Spelled as text: `join` already resolves `..` on Windows verbatim paths.
        let name = f.trashed().file_name().unwrap().to_string_lossy().into_owned();
        f.before[0].trash_path = [&*f.trash.to_string_lossy(), "..", "trash", &name]
            .join(std::path::MAIN_SEPARATOR_STR);
        assert_eq!(f.run(), CarryOverReport::default());
        assert!(f.trashed().exists());
    }

    #[test]
    fn a_failed_restore_leaves_neither_model_nor_companions_subject_to_cleanup() {
        let f = Fixture::new(true);
        f.fail_restore();
        let row = db::companions::list_companions(&f.conn, f.id)
            .unwrap()
            .pop()
            .unwrap();
        assert!(row.deleted_at.is_none() && row.trash_path.is_none());
        assert_eq!(
            fs::read(&f.before[0].companions[0].trash_path).unwrap(),
            b"notes"
        );
    }

    #[test]
    fn a_failed_companion_alone_is_exempt_from_cleanup() {
        let f = Fixture::new(true);
        let extras = f.path.with_file_name("m_extras");
        assert_eq!(
            apply(&StdModelTrashFs, &f.conn, &f.before, &f.trash, &[extras]).restored,
            1
        );
        let row = db::companions::list_companions(&f.conn, f.id)
            .unwrap()
            .pop()
            .unwrap();
        assert!(row.deleted_at.is_none() && row.trash_path.is_none());
        assert_eq!(
            fs::read(&f.before[0].companions[0].trash_path).unwrap(),
            b"notes"
        );
    }

    #[test]
    fn a_backup_that_already_has_the_model_in_the_trash_is_left_alone() {
        let f = Fixture::new(false);
        db::soft_delete_file(&f.conn, f.id, None, "old").unwrap();
        assert_eq!(f.run(), CarryOverReport::default());
        let row = db::get_file(&f.conn, f.id).unwrap().unwrap();
        assert_eq!(row.deleted_at.as_deref(), Some("old"));
        assert!(row.trash_path.is_none());
    }

    #[test]
    fn a_later_backup_of_the_relinked_catalog_still_validates() {
        use crate::catalog_restore::{validate_catalog_db_bytes, StdRestoreFs, TrashPolicy};
        let f = Fixture::new(false);
        f.fail_restore();
        let later = f.root.0.join("later.db");
        f.conn
            .backup(rusqlite::MAIN_DB, &later, rusqlite::backup::NO_PROGRESS)
            .unwrap();
        validate_catalog_db_bytes(
            &fs::read(later).unwrap(),
            &[],
            &TrashPolicy {
                desktop_trash: Some(&f.trash),
                catalog_roots: &[],
            },
            &[],
            &StdRestoreFs::new(f.root.0.clone()),
        )
        .unwrap();
    }
}
