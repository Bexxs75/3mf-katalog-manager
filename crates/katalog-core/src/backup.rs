//! Copy of the catalog database taken right before an update is installed, so a
//! schema change of the new version can be undone by installing the old one again.
use std::path::{Path, PathBuf};

use rusqlite::Connection;

pub const KEEP: usize = 3;
const PREFIX: &str = "Katalog-Sicherung_";
const KEEP_SCHEMA: usize = 2;

#[derive(Clone, Copy, PartialEq, Debug)]
enum BackupKind {
    Normal,
    StableOrigin,
    Schema,
}

pub fn file_name(from: &str, to: &str) -> Result<String, String> {
    if semver::Version::parse(from).is_err() || semver::Version::parse(to).is_err() {
        return Err("Ungültige Version für die Sicherung".into());
    }
    Ok(format!(
        "{PREFIX}{}_vor-Update_{from}_auf_{to}.db",
        chrono::Local::now().format("%Y-%m-%d_%H%M")
    ))
}

pub fn schema_file_name(from: i64, to: i64) -> String {
    format!(
        "{PREFIX}{}_vor-Schema-Migration_{from}_auf_{to}.db",
        chrono::Local::now().format("%Y-%m-%d_%H%M")
    )
}

pub fn create(conn: &Connection, dir: &Path, from: &str, to: &str) -> Result<PathBuf, String> {
    create_named(conn, dir, &file_name(from, to)?)
}

pub fn create_schema(conn: &Connection, dir: &Path, from: i64, to: i64) -> Result<PathBuf, String> {
    create_named(conn, dir, &schema_file_name(from, to))
}

/// Fills the empty file `path` with a copy of the catalog without its keys.
pub(crate) fn write_copy(conn: &Connection, path: &Path) -> Result<(), String> {
    let mut dst = Connection::open(path).map_err(|e| e.to_string())?;
    // A page budget covering the whole database, so the copy finishes in a single
    // step: `run_to_completion` sleeps `pause_between_pages` after every step that
    // isn't the last one, and the caller already holds the catalog lock for the
    // duration, so there is no concurrent writer for that pause to make room for.
    rusqlite::backup::Backup::new(conn, &mut dst)
        .map_err(|e| e.to_string())?
        .run_to_completion(i32::MAX, std::time::Duration::from_millis(250), None)
        .map_err(|e| e.to_string())?;
    // Update backups can be handed on or restored elsewhere: keys stay out of them.
    crate::db::scrub_secrets(&dst).map_err(|e| e.to_string())
}

/// Moves a finished, checked copy to its name as a schema backup without replacing one.
/// Rotation is up to the caller, once the copy has served its purpose.
pub(crate) fn publish_schema(
    temp: &Path,
    dir: &Path,
    from: i64,
    to: i64,
) -> std::io::Result<PathBuf> {
    let name = schema_file_name(from, to);
    let mut path = dir.join(&name);
    let mut suffix = 1;
    loop {
        match crate::file_rename::rename_no_replace(temp, &path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
                path = dir.join(format!("{}_{suffix}.db", name.trim_end_matches(".db")));
            }
            Err(e) => return Err(e),
        }
    }
}

pub(crate) fn prune_after(dir: &Path, newest: &Path) {
    // A surplus file that cannot be deleted must not undo what already succeeded.
    if let Err(e) = prune_preserving(dir, KEEP, Some(newest)) {
        log::warn!(target: "update", "Alte Sicherungen konnten nicht aufgeräumt werden: {e}");
    }
}

fn create_named(conn: &Connection, dir: &Path, name: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::safe_file::harden_permissions(dir);
    // Reserve a unique name atomically: retries within a minute must not destroy
    // an earlier catalog copy, nor follow a pre-existing symlink.
    let mut path = dir.join(name);
    let mut suffix = 1;
    loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
                path = dir.join(format!("{}_{suffix}.db", name.trim_end_matches(".db")));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    crate::safe_file::harden_permissions(&path);
    if let Err(error) = write_copy(conn, &path) {
        // An incomplete copy must not count toward retention on a later attempt.
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    crate::safe_file::harden_permissions(&path);
    // A stray old backup that can't be deleted (e.g. permissions, a locked file on
    // Windows) must not block this install forever: the new backup above already
    // succeeded, so just leave the surplus for the next prune to try again.
    prune_after(dir, &path);
    Ok(path)
}

/// From this many models on, removing models from the catalog takes a backup first: the removal
/// deletes their tags, collections and print log for good, and nothing else could bring them back.
pub const REMOVAL_BACKUP_THRESHOLD: usize = 20;
const REMOVAL_SUFFIX: &str = "_vor-Entfernen";

/// True only for the names `create_before_removal` writes: `<prefix><date>_<HHMM>_vor-Entfernen.zip`,
/// or with the collision suffix `_<n>` (n >= 2) before `.zip`. Any other ZIP in the folder is not ours.
fn is_removal_backup(name: &str) -> bool {
    static NAME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"^Katalog-Sicherung_(\d{4}-\d{2}-\d{2}_\d{4})_vor-Entfernen(?:_(\d+))?\.zip$",
        )
        .unwrap()
    });
    let Some(caps) = NAME.captures(name) else {
        return false;
    };
    if chrono::NaiveDateTime::parse_from_str(&caps[1], "%Y-%m-%d_%H%M").is_err() {
        return false;
    }
    caps.get(2).is_none_or(|n| {
        !n.as_str().starts_with('0') && n.as_str().parse::<u64>().is_ok_and(|n| n >= 2)
    })
}

/// Why no backup before a removal was made. Both mean the caller must not remove anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalBackupError {
    /// The catalog database is bigger than "Restore catalog" accepts, so the archive could not be restored.
    TooLarge,
    Failed(String),
}

impl std::fmt::Display for RemovalBackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("catalog.db is larger than the restore accepts"),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

impl From<String> for RemovalBackupError {
    fn from(reason: String) -> Self {
        Self::Failed(reason)
    }
}

/// Writes a complete catalog backup into `dir` before models are removed from the catalog. It is
/// the same archive "Back up catalog" writes (database without secrets plus `settings_json`), so
/// it can be restored in the settings. Only the newest [`KEEP`] of these archives stay.
/// Any error means there is no backup, and the caller must not remove anything.
/// A catalog whose database exceeds what the restore accepts gets no archive and
/// [`RemovalBackupError::TooLarge`]: a backup that cannot be restored is no backup.
pub fn create_before_removal(
    conn: &Connection,
    dir: &Path,
    settings_json: &str,
) -> Result<PathBuf, RemovalBackupError> {
    create_before_removal_limited(
        conn,
        dir,
        settings_json,
        crate::catalog_restore::MAX_IMPORT_DB_BYTES,
    )
}

fn create_before_removal_limited(
    conn: &Connection,
    dir: &Path,
    settings_json: &str,
    max_db_bytes: u64,
) -> Result<PathBuf, RemovalBackupError> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::safe_file::harden_permissions(dir);
    let stem = format!(
        "{PREFIX}{}{REMOVAL_SUFFIX}",
        chrono::Local::now().format("%Y-%m-%d_%H%M")
    );
    // Never replace an earlier archive: a second removal within the minute gets its own name.
    let mut dest = dir.join(format!("{stem}.zip"));
    let mut suffix = 1;
    while std::fs::symlink_metadata(&dest).is_ok() {
        suffix += 1;
        dest = dir.join(format!("{stem}_{suffix}.zip"));
    }
    let (snapshot_path, snapshot_file) =
        crate::safe_file::create_private_temp(dir, ".removal-snapshot", ".db")
            .map_err(|e| e.to_string())?;
    drop(snapshot_file);
    let written = crate::catalog_export::snapshot(conn, &snapshot_path)
        .map_err(RemovalBackupError::Failed)
        .and_then(|()| {
            // The snapshot is exactly the `catalog.db` the archive will hold: check it before writing.
            let size = std::fs::metadata(&snapshot_path)
                .map_err(|e| RemovalBackupError::Failed(e.to_string()))?
                .len();
            if size > max_db_bytes {
                return Err(RemovalBackupError::TooLarge);
            }
            crate::catalog_export::write_zip_atomically(&snapshot_path, settings_json, &dest)
                .map_err(|e| RemovalBackupError::Failed(e.to_string()))
        });
    let _ = std::fs::remove_file(&snapshot_path);
    written?;
    crate::safe_file::harden_permissions(&dest);
    // A surplus archive that cannot be deleted must not undo the backup that just succeeded.
    if let Err(e) = prune_removal_backups(dir, KEEP, &dest) {
        log::warn!(target: "backup", "Alte Sicherungen vor dem Entfernen konnten nicht aufgeräumt werden: {e}");
    }
    Ok(dest)
}

/// Keeps the newest `keep` removal backups, `newest` among them; nothing else in `dir` is touched.
fn prune_removal_backups(dir: &Path, keep: usize, newest: &Path) -> std::io::Result<()> {
    let mut older = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path == newest
            || !entry.file_type()?.is_file()
            || !is_removal_backup(&entry.file_name().to_string_lossy())
        {
            continue;
        }
        older.push((entry.metadata()?.modified()?, path));
    }
    older.sort();
    let excess = (older.len() + 1).saturating_sub(keep);
    for (_, path) in older.into_iter().take(excess) {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

// Keep the unprotected entry point available for callers pruning outside create().
#[allow(dead_code)]
pub fn prune(dir: &Path, keep: usize) -> std::io::Result<()> {
    prune_preserving(dir, keep, None)
}

/// How a backup file came about, read from its name. The name is only used for
/// display and retention, never to decide what may be touched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupLabel {
    /// Version of the app the copy was taken from (updater copies only).
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    /// Schema versions (copies taken before a schema migration only).
    pub from_schema: Option<i64>,
    pub to_schema: Option<i64>,
}

/// Parses the name of a backup made by the updater or before a schema migration;
/// `None` for anything else, including names with an impossible date or version.
pub fn parse_backup_name(name: &str) -> Option<BackupLabel> {
    static NAME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^Katalog-Sicherung_(\d{4}-\d{2}-\d{2}_\d{4})_vor-(?:Update_([0-9A-Za-z.+-]+)_auf_([0-9A-Za-z.+-]+)|Schema-Migration_(\d+)_auf_(\d+))(?:_(\d+))?\.db$").unwrap()
    });
    let caps = NAME.captures(name)?;
    chrono::NaiveDateTime::parse_from_str(&caps[1], "%Y-%m-%d_%H%M").ok()?;
    if caps.get(4).is_some() {
        return Some(BackupLabel {
            from_version: None,
            to_version: None,
            from_schema: caps[4].parse().ok(),
            to_schema: caps[5].parse().ok(),
        });
    }
    let from = caps.get(2)?.as_str();
    let to = caps.get(3)?.as_str();
    semver::Version::parse(from).ok()?;
    semver::Version::parse(to).ok()?;
    Some(BackupLabel {
        from_version: Some(from.to_string()),
        to_version: Some(to.to_string()),
        from_schema: None,
        to_schema: None,
    })
}

// Only names produced by the updater belong to its retention policy.
fn backup_kind(name: &str) -> Option<BackupKind> {
    if name.starts_with("catalog-vor-") && name.ends_with(".db") {
        return Some(BackupKind::Normal);
    }
    let label = parse_backup_name(name)?;
    let Some(from) = label.from_version else {
        return Some(BackupKind::Schema);
    };
    Some(if from.contains('-') {
        BackupKind::Normal
    } else {
        BackupKind::StableOrigin
    })
}

fn prune_preserving(dir: &Path, keep: usize, protected: Option<&Path>) -> std::io::Result<()> {
    for kind in [
        BackupKind::Normal,
        BackupKind::StableOrigin,
        BackupKind::Schema,
    ] {
        let reserved = protected
            .and_then(|p| p.file_name()?.to_str())
            .and_then(backup_kind)
            == Some(kind);
        let limit = (if kind == BackupKind::Schema {
            KEEP_SCHEMA
        } else {
            keep
        })
        .saturating_sub(usize::from(reserved));
        let mut backups = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if (kind != BackupKind::StableOrigin && protected == Some(path.as_path()))
                || !entry.file_type()?.is_file()
            {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if backup_kind(&name) != Some(kind) {
                continue;
            }
            let metadata = entry.metadata()?;
            let time = metadata.created().or_else(|_| metadata.modified())?;
            let stamp = if name.starts_with(PREFIX) {
                name[PREFIX.len()..PREFIX.len() + 15].to_string()
            } else {
                chrono::DateTime::<chrono::Local>::from(time)
                    .format("%Y-%m-%d_%H%M")
                    .to_string()
            };
            backups.push((stamp, time, path));
        }
        backups.sort();
        if kind == BackupKind::StableOrigin {
            // The oldest stable-origin backup is the way back to the original
            // stable version and must never be displaced. Keep it and the newest;
            // schema backups and normal updates rotate in separate pools.
            let newest = backups.len().saturating_sub(1);
            for (index, (_, _, path)) in backups.into_iter().enumerate() {
                if index != 0 && index != newest && protected != Some(path.as_path()) {
                    std::fs::remove_file(path)?;
                }
            }
        } else {
            let excess = backups.len().saturating_sub(limit);
            for (_, _, path) in backups.into_iter().take(excess) {
                std::fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mfk-upd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Sets the modification time of a directory. Windows opens a directory only with
    /// backup semantics, and changing its times needs the right to write attributes.
    fn set_dir_modified(dir: &Path, time: std::time::SystemTime) {
        #[cfg(windows)]
        let handle = {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            std::fs::OpenOptions::new()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(dir)
        };
        #[cfg(not(windows))]
        let handle = std::fs::File::open(dir);
        handle.unwrap().set_modified(time).unwrap();
    }

    #[test]
    fn an_update_backup_never_carries_the_api_key() {
        const KEY: &str = "TVKEY-0123456789-abcdefghijkl";
        let dir = tmp("no-key");
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let db_path = work.join("catalog.db");
        let conn = crate::db::connect(&db_path).unwrap();
        crate::db::thingiverse::set_enabled(&conn, true).unwrap();
        crate::db::thingiverse::set_token(&conn, &crate::thingiverse::Token::parse(KEY).unwrap())
            .unwrap();
        let has_key = |p: &Path| {
            std::fs::read(p)
                .unwrap()
                .windows(KEY.len())
                .any(|w| w == KEY.as_bytes())
        };
        assert!(
            has_key(&db_path),
            "precondition: the working database holds the key"
        );
        let copy = create(&conn, &dir.join("backups"), "0.17.1", "0.18.0").unwrap();
        assert!(
            !has_key(&copy),
            "the key is in the bytes of the update backup"
        );
        let restored = Connection::open(&copy).unwrap();
        assert!(crate::db::thingiverse::get_token(&restored)
            .unwrap()
            .is_none());
        assert!(crate::db::thingiverse::get_enabled(&restored).unwrap());
        assert!(has_key(&db_path));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_backup_never_carries_the_key_of_a_printer() {
        const KEY: &str = "PRKEY0123456789abcdef0123456789";
        let dir = tmp("no-printer-key");
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let db_path = work.join("catalog.db");
        let conn = crate::db::connect(&db_path).unwrap();
        conn.execute(
            "INSERT INTO printers (id, name, position) VALUES (1, 'Sovol SV08', 0)",
            [],
        )
        .unwrap();
        let key = crate::printer_link::api_key::ApiKey::parse(KEY).unwrap();
        crate::db::printer_link::save_connection_after_test(
            &conn,
            1,
            "moonraker",
            "192.168.1.60",
            Some(&key),
            "",
            "",
            1.0,
        )
        .unwrap();
        let has_key = |p: &Path| {
            std::fs::read(p)
                .unwrap()
                .windows(KEY.len())
                .any(|w| w == KEY.as_bytes())
        };
        assert!(
            has_key(&db_path),
            "precondition: the working database holds the key"
        );
        let copy = create(&conn, &dir.join("backups"), "0.17.1", "0.18.0").unwrap();
        assert!(
            !has_key(&copy),
            "the key is in the bytes of the update backup"
        );
        let restored = Connection::open(&copy).unwrap();
        let connection = crate::db::printer_link::get_connection(&restored, 1)
            .unwrap()
            .unwrap();
        assert_eq!(connection.address, "192.168.1.60");
        assert!(!connection.has_api_key);
        assert!(has_key(&db_path));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_names_are_read_back_and_look_alikes_are_refused() {
        let update =
            parse_backup_name("Katalog-Sicherung_2026-11-03_1432_vor-Update_0.17.1_auf_0.18.0.db")
                .unwrap();
        assert_eq!(
            (update.from_version.as_deref(), update.to_version.as_deref()),
            (Some("0.17.1"), Some("0.18.0"))
        );
        assert_eq!((update.from_schema, update.to_schema), (None, None));
        let schema = parse_backup_name(&schema_file_name(54, 55)).unwrap();
        assert_eq!((schema.from_schema, schema.to_schema), (Some(54), Some(55)));
        assert_eq!(schema.from_version, None);
        // A collision suffix does not change what the copy is.
        assert!(parse_backup_name(
            "Katalog-Sicherung_2026-11-03_1432_vor-Schema-Migration_54_auf_55_2.db"
        )
        .is_some());
        for bad in [
            "Katalog-Sicherung_2026-13-03_1432_vor-Update_0.17.1_auf_0.18.0.db",
            "Katalog-Sicherung_2026-11-03_1432_vor-Update_x_auf_0.18.0.db",
            "../Katalog-Sicherung_2026-11-03_1432_vor-Update_0.17.1_auf_0.18.0.db",
            "Katalog-Sicherung_2026-11-03_1432_vor-Update_0.17.1_auf_0.18.0.db.tmp",
            "catalog.db",
        ] {
            assert!(parse_backup_name(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn stable_origin_survives_schema_and_rc_updates_and_keeps_oldest_and_latest() {
        let dir = tmp("three-classes");
        std::fs::create_dir_all(&dir).unwrap();
        let names = [
            "Katalog-Sicherung_2026-10-01_0900_vor-Update_0.15.3_auf_0.16.0-2.db",
            "Katalog-Sicherung_2026-10-02_0900_vor-Schema-Migration_3_auf_4.db",
            "Katalog-Sicherung_2026-10-03_0900_vor-Update_0.16.0-2_auf_0.16.0-3.db",
            "Katalog-Sicherung_2026-10-04_0900_vor-Schema-Migration_4_auf_5.db",
            "Katalog-Sicherung_2026-10-05_0900_vor-Update_0.16.0-3_auf_0.16.0-4.db",
            "Katalog-Sicherung_2026-10-06_0900_vor-Update_0.16.0-4_auf_0.16.0.db",
            "Katalog-Sicherung_2026-10-07_0900_vor-Update_0.16.0_auf_0.17.0-1.db",
        ];
        for name in names {
            let path = dir.join(name);
            std::fs::write(&path, b"x").unwrap();
            prune_preserving(&dir, KEEP, Some(&path)).unwrap();
            assert!(
                dir.join(names[0]).exists(),
                "first stable origin must survive {name}"
            );
        }
        for name in names {
            assert!(dir.join(name).exists(), "missing {name}");
        }
        let newest =
            dir.join("Katalog-Sicherung_2026-10-08_0900_vor-Update_0.17.0_auf_0.18.0-1.db");
        std::fs::write(&newest, b"x").unwrap();
        prune_preserving(&dir, KEEP, Some(&newest)).unwrap();
        assert!(dir.join(names[0]).exists());
        assert!(newest.exists());
        assert!(!dir.join(names[6]).exists(), "middle stable origin rotates");
        for name in &names[1..6] {
            assert!(dir.join(name).exists());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn safe_names_and_collisions_preserve_the_original_copy() {
        assert!(file_name("../0.15.3", "0.16.0-2").is_err());
        assert!(file_name("0.15.3", "0.16.0-2/evil").is_err());
        let name = file_name("0.15.3", "0.16.0-2").unwrap();
        assert!(name.starts_with("Katalog-Sicherung_"));
        assert!(name.ends_with("_vor-Update_0.15.3_auf_0.16.0-2.db"));
        assert!(!name.contains([':', '/', ' ']));
        let conn = crate::db::connect_in_memory().unwrap();
        let dir = tmp("collision");
        let first = create_named(&conn, &dir, &name).unwrap();
        conn.execute("INSERT INTO app_settings VALUES ('collision', 'new')", [])
            .unwrap();
        let second = create_named(&conn, &dir, &name).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            backup_kind(second.file_name().unwrap().to_str().unwrap()),
            Some(BackupKind::StableOrigin)
        );
        let saved = Connection::open(first).unwrap();
        let count: i64 = saved
            .query_row(
                "SELECT COUNT(*) FROM app_settings WHERE key='collision'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        // Windows cannot remove a folder that holds an open database.
        drop(saved);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_two_schema_copies_and_recognizes_only_owned_names() {
        let dir = tmp("rollback-limit");
        std::fs::create_dir_all(&dir).unwrap();
        for day in 1..5 {
            std::fs::write(
                dir.join(format!(
                    "Katalog-Sicherung_2026-10-{day:02}_0930_vor-Schema-Migration_3_auf_4.db"
                )),
                b"x",
            )
            .unwrap();
        }
        prune(&dir, KEEP).unwrap();
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names.len(), 2);
        assert!(names[0].to_str().unwrap().contains("2026-10-03"));
        assert!(names[1].to_str().unwrap().contains("2026-10-04"));
        assert_eq!(
            backup_kind(
                "Katalog-Sicherung_2026-10-01_0930_vor-Update_0.15.3_auf_0.16.0-2_foreign.db"
            ),
            None
        );
        assert_eq!(
            backup_kind("catalog-vor-schema-3-auf-4.db"),
            Some(BackupKind::Normal)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rollback_copies_survive_normal_rotation() {
        let dir = tmp("rollback");
        std::fs::create_dir_all(&dir).unwrap();
        let rollback = "Katalog-Sicherung_2026-10-01_0930_vor-Update_0.15.3_auf_0.16.0-2.db";
        let schema = "Katalog-Sicherung_2026-10-01_0931_vor-Schema-Migration_3_auf_4.db";
        for name in [rollback, schema, "fremd.txt", "Katalog-Sicherung_fremd.db"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        for day in 2..7 {
            std::fs::write(
                dir.join(format!(
                    "Katalog-Sicherung_2026-10-{day:02}_0930_vor-Update_0.16.0-2_auf_0.16.0-3.db"
                )),
                b"x",
            )
            .unwrap();
        }
        prune(&dir, KEEP).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 7);
        assert!(dir.join(rollback).exists());
        assert!(dir.join(schema).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn creates_a_readable_copy_named_after_the_new_version() {
        let conn = crate::db::connect_in_memory().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('probe', 'x')",
            [],
        )
        .unwrap();
        let dir = tmp("create");
        let path = create(&conn, &dir, "0.15.0", "0.15.1").unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("Katalog-Sicherung_"));
        assert!(name.ends_with("_vor-Update_0.15.0_auf_0.15.1.db"));
        let copy = rusqlite::Connection::open(&path).unwrap();
        let v: String = copy
            .query_row(
                "SELECT value FROM app_settings WHERE key='probe'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "x");
        // Windows cannot remove a folder that holds an open database.
        drop(copy);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeps_only_the_newest_three() {
        let dir = tmp("prune");
        std::fs::create_dir_all(&dir).unwrap();
        let base =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for (i, v) in ["0.15.1", "0.15.2", "0.15.3", "0.15.4"].iter().enumerate() {
            let p = dir.join(format!("catalog-vor-{v}.db"));
            std::fs::write(&p, b"x").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(base + std::time::Duration::from_secs(i as u64 * 60))
                .unwrap();
        }
        std::fs::write(dir.join("fremd.txt"), b"x").unwrap();
        prune(&dir, KEEP).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "catalog-vor-0.15.2.db",
                "catalog-vor-0.15.3.db",
                "catalog-vor-0.15.4.db",
                "fremd.txt"
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeps_newest_created_backups_after_old_backups_are_modified() {
        let dir = tmp("prune-created");
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = Vec::new();
        for version in ["1", "2", "3", "4"] {
            let path = dir.join(format!("catalog-vor-{version}.db"));
            std::fs::write(&path, b"x").unwrap();
            if std::fs::metadata(&path).unwrap().created().is_err() {
                std::fs::remove_dir_all(&dir).unwrap();
                return;
            }
            paths.push(path);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        for path in &paths[..2] {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(later)
                .unwrap();
        }

        prune(&dir, KEEP).unwrap();

        assert!(!paths[0].exists());
        for path in &paths[1..] {
            assert!(path.exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn preserves_just_created_backup_even_with_oldest_timestamps() {
        let dir = tmp("prune-protected");
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = Vec::new();
        let base =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for (i, version) in ["1", "2", "3", "4"].iter().enumerate() {
            let path = dir.join(format!("catalog-vor-{version}.db"));
            std::fs::write(&path, b"x").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(base + std::time::Duration::from_secs(i as u64 * 60))
                .unwrap();
            paths.push(path);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }

        prune_preserving(&dir, KEEP, Some(&paths[0])).unwrap();

        assert!(paths[0].exists());
        assert!(!paths[1].exists());
        assert!(paths[2].exists());
        assert!(paths[3].exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn directories_named_like_backups_are_not_touched() {
        let conn = crate::db::connect_in_memory().unwrap();
        let dir = tmp("prune-stuck");
        std::fs::create_dir_all(&dir).unwrap();
        let base =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        // Retention owns regular backup files only, not unrelated directories.
        let stuck = dir.join("catalog-vor-0.1.db");
        std::fs::create_dir(&stuck).unwrap();
        set_dir_modified(&stuck, base);
        for (i, v) in ["0.2", "0.3"].iter().enumerate() {
            let p = dir.join(format!("catalog-vor-{v}.db"));
            std::fs::write(&p, b"x").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(base + std::time::Duration::from_secs((i + 1) as u64 * 60))
                .unwrap();
        }
        let path = create(&conn, &dir, "0.16.0-3", "0.16.0-4")
            .expect("a prune failure must not fail the backup itself");
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("Katalog-Sicherung_"));
        assert!(name.ends_with("_vor-Update_0.16.0-3_auf_0.16.0-4.db"));
        assert!(stuck.exists(), "the undeletable entry must still be there");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fails_when_the_target_cannot_be_created() {
        let conn = crate::db::connect_in_memory().unwrap();
        let dir = tmp("blocked");
        std::fs::write(&dir, b"a file, not a directory").unwrap();
        assert!(create(&conn, &dir, "0.15.0", "0.15.1").is_err());
        std::fs::remove_file(&dir).unwrap();
    }

    #[test]
    fn only_names_written_by_the_removal_backup_count_as_removal_backups() {
        for name in [
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen.zip",
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen_2.zip",
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen_17.zip",
        ] {
            assert!(is_removal_backup(name), "{name}");
        }
        for name in [
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen_archiv.zip",
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen_1.zip",
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen_02.zip",
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen_2.zip.bak",
            "Katalog-Sicherung_2026-11-28_1405_vor-Entfernen.db",
            "Katalog-Sicherung_2026-13-45_2561_vor-Entfernen.zip",
            "Katalog-Sicherung_2026-11-28_14_vor-Entfernen.zip",
            "Katalog-Sicherung_xxxx-xx-xx_xxxx_vor-Entfernen.zip",
            "Meine-Katalog-Sicherung_2026-11-28_1405_vor-Entfernen.zip",
            "Fremd_Katalog-Sicherung_2026-11-28_1405_vor-Entfernen.zip",
            "Katalog-Sicherung_2026-11-28_1405_vor-Update_0.18.0_auf_0.19.0.zip",
        ] {
            assert!(!is_removal_backup(name), "{name}");
        }
    }

    #[test]
    fn a_foreign_zip_with_a_similar_name_survives_the_removal_backup_rotation() {
        let dir = tmp("removal-rotation");
        let conn = crate::db::connect_in_memory().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let foreign = dir.join("Katalog-Sicherung_2026-01-01_1200_vor-Entfernen_archiv.zip");
        std::fs::write(&foreign, b"mine").unwrap();
        for _ in 0..5 {
            create_before_removal(&conn, &dir, "{}").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(std::fs::read(&foreign).unwrap(), b"mine");
        let ours = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|e| is_removal_backup(&e.as_ref().unwrap().file_name().to_string_lossy()))
            .count();
        assert_eq!(ours, KEEP);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The timestamp part of a removal-backup name (`Katalog-Sicherung_YYYY-MM-DD_HHMM`), cut off at the marker.
    fn minute_stamp_of(path: &Path) -> String {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        name.split("_vor-Entfernen").next().unwrap().to_string()
    }

    /// Issue #121: the name only has minute precision. Two removals in the same minute must not
    /// replace each other, and the retention rule (newest `KEEP`) must count the `_<n>` names.
    #[test]
    fn removal_backups_of_the_same_minute_do_not_overwrite_each_other_and_are_counted_by_the_rotation(
    ) {
        let stem_of = minute_stamp_of;
        // The clock may roll over to the next minute mid-test; then the scenario is not the one under test, so try again.
        for attempt in 0..5 {
            let dir = tmp(&format!("removal-same-minute-{attempt}"));
            std::fs::create_dir_all(&dir).unwrap();
            let conn = crate::db::connect_in_memory().unwrap();
            let older = dir.join("Katalog-Sicherung_2020-01-01_0000_vor-Entfernen.zip");
            std::fs::write(&older, b"older minute").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));

            let first = create_before_removal(&conn, &dir, r#"{"n":1}"#).unwrap();
            let first_bytes = std::fs::read(&first).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            let second = create_before_removal(&conn, &dir, r#"{"n":2}"#).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            let third = create_before_removal(&conn, &dir, r#"{"n":3}"#).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            let fourth = create_before_removal(&conn, &dir, r#"{"n":4}"#).unwrap();
            let all = [&first, &second, &third, &fourth];
            if all.iter().any(|path| stem_of(path) != stem_of(&first)) {
                std::fs::remove_dir_all(&dir).unwrap();
                continue;
            }

            // Same minute: four different names (plain, _2, _3, _4), all valid removal-backup names.
            let names: Vec<String> = all
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            let base = names[0].trim_end_matches(".zip").to_string();
            assert_eq!(
                names,
                [
                    format!("{base}.zip"),
                    format!("{base}_2.zip"),
                    format!("{base}_3.zip"),
                    format!("{base}_4.zip")
                ]
            );
            assert!(
                names.iter().all(|name| is_removal_backup(name)),
                "{names:?}"
            );

            // Rotation: five archives were there (older minute + four of this minute), the newest KEEP stay.
            let mut left: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| is_removal_backup(name))
                .collect();
            left.sort();
            assert_eq!(left.len(), KEEP, "{left:?}");
            assert_eq!(left, [names[1].clone(), names[2].clone(), names[3].clone()]);
            assert!(!older.exists() && !first.exists());
            // The archive written last is intact and is not the one written first (nothing was overwritten with it).
            assert!(fourth.is_file() && std::fs::metadata(&fourth).unwrap().len() > 0);
            assert_ne!(std::fs::read(&fourth).unwrap(), first_bytes);
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
        panic!("the clock rolled over to a new minute in every attempt");
    }

    /// Issue #121, second half: an archive of the same minute that exists already is never replaced.
    #[test]
    fn an_existing_archive_of_the_current_minute_is_kept_untouched() {
        for attempt in 0..5 {
            let dir = tmp(&format!("removal-existing-{attempt}"));
            std::fs::create_dir_all(&dir).unwrap();
            let conn = crate::db::connect_in_memory().unwrap();
            let first = create_before_removal(&conn, &dir, "{}").unwrap();
            let before = std::fs::read(&first).unwrap();
            let second = create_before_removal(&conn, &dir, "{}").unwrap();
            if minute_stamp_of(&first) != minute_stamp_of(&second) {
                std::fs::remove_dir_all(&dir).unwrap();
                continue;
            }
            assert_ne!(first, second);
            assert_eq!(
                std::fs::read(&first).unwrap(),
                before,
                "the earlier archive must stay byte-identical"
            );
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
        panic!("the clock rolled over to a new minute in every attempt");
    }

    #[test]
    fn a_catalog_database_over_the_restore_limit_gets_no_backup_and_leaves_nothing_behind() {
        let dir = tmp("removal-too-large");
        let conn = crate::db::connect_in_memory().unwrap();
        // The real limit is 256 MiB; a tiny one stands in for it.
        assert_eq!(
            create_before_removal_limited(&conn, &dir, "{}", 1024),
            Err(RemovalBackupError::TooLarge)
        );
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(
            left.is_empty(),
            "no archive and no temp file may stay: {left:?}"
        );
        let path = create_before_removal_limited(&conn, &dir, "{}", u64::MAX).unwrap();
        assert!(path.is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
