//! Creating and upgrading the catalog when the web server starts, for installations without
//! the desktop app. Stricter than [`super::connect`]: nothing is created over or next to
//! something unreadable, and without a checked backup nothing is upgraded.
use super::{error::DbError, instance_lock::InstanceLock, migrations, repository};
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

const SIDECARS: [&str; 3] = ["-journal", "-wal", "-shm"];
/// Tables whose rows no migration may drop or invent.
const COUNTED: [&str; 5] = [
    "files",
    "folders",
    "filament_spools",
    "printers",
    "print_log",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogState {
    /// The name is free (not merely unreadable).
    Missing,
    Current,
    Outdated {
        from: i64,
    },
    /// Left behind by a crashed writer; only a writing connection can read the version.
    NeedsRecovery,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgrade {
    pub from: i64,
    pub to: i64,
    pub backup: PathBuf,
}

fn other(text: impl Into<String>) -> DbError {
    DbError::Other(text.into())
}

/// The system's reason, with a plain hint where the user can do something about it.
pub fn explain_io(path: &Path, e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => format!(
            "{} ist für den Benutzer des Servers nicht les- und beschreibbar ({e}); Eigentümer/Rechte des Ordners und der Dateien prüfen, nicht schreibgeschützt (:ro) einhängen",
            path.display()
        ),
        _ => format!("{}: {e}", path.display()),
    }
}

fn explain_sqlite(e: rusqlite::Error) -> DbError {
    match e.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => other(format!(
            "Katalog wird gerade von einem anderen Programm benutzt ({e})"
        )),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => {
            other(format!("Katalogdatei ist beschädigt ({e})"))
        }
        _ => e.into(),
    }
}

fn has_table(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [name],
        |r| r.get(0),
    )
}

/// Version of an opened catalog. A database of another program must not get our tables.
fn state_of(conn: &Connection) -> Result<CatalogState, DbError> {
    let read = || -> rusqlite::Result<(i64, bool)> {
        Ok((
            conn.pragma_query_value(None, "user_version", |r| r.get(0))?,
            has_table(conn, "files")? && has_table(conn, "folders")?,
        ))
    };
    let (version, is_catalog) = read().map_err(DbError::from)?;
    let supported = migrations::CURRENT_SCHEMA_VERSION;
    if version > supported {
        return Err(DbError::NewerSchema {
            found: version,
            supported,
        });
    }
    if !is_catalog || version < 0 {
        return Err(other("Die Datenbank ist kein Katalog (Tabellen fehlen)"));
    }
    Ok(if version == supported {
        CatalogState::Current
    } else {
        CatalogState::Outdated { from: version }
    })
}

/// Looks at the catalog without changing anything. Whatever is there but cannot be used
/// is an error, never `Missing`.
pub fn catalog_state(path: &Path) -> Result<CatalogState, DbError> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(CatalogState::Missing),
        Err(e) => return Err(other(format!("Katalog nicht erreichbar: {e}"))),
        Ok(_) => {}
    }
    let real = path
        .canonicalize()
        .map_err(|e| other(format!("Katalog nicht erreichbar: {e}")))?;
    let meta = real
        .metadata()
        .map_err(|e| other(format!("Katalog nicht erreichbar: {e}")))?;
    if !meta.is_file() {
        return Err(other("Der Katalogpfad ist keine Datei"));
    }
    if meta.len() == 0 {
        return Err(other(
            "Katalogdatei ist leer (0 Byte); sie wird nicht überschrieben",
        ));
    }
    let checked = Connection::open_with_flags(&real, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(DbError::from)
        .and_then(|conn| state_of(&conn));
    match checked {
        Err(DbError::Sqlite(e)) => {
            let unfinished = SIDECARS[..2].iter().any(|suffix| {
                std::fs::metadata(with_suffix(&real, suffix)).is_ok_and(|m| m.len() > 0)
            });
            match e.sqlite_error_code() {
                Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen) if unfinished => {
                    Ok(CatalogState::NeedsRecovery)
                }
                _ => Err(explain_sqlite(e)),
            }
        }
        result => result,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Working copies carry the name of their catalog: another one in the same folder has its own
/// lock and may be at work, too.
fn temp_prefix(catalog: &Path) -> String {
    let name = catalog.file_name().unwrap_or_default().to_string_lossy();
    format!(".{name}-work")
}

/// Exactly the names `create_private_temp` makes here, and SQLite's side files of them.
fn is_temp_name(name: &str, prefix: &str) -> bool {
    let Some(rest) = name.strip_prefix(prefix).and_then(|r| r.strip_prefix('.')) else {
        return false;
    };
    let Some((numbers, side)) = rest.split_once(".db") else {
        return false;
    };
    (side.is_empty() || SIDECARS.contains(&side))
        && numbers.split('-').count() == 3
        && numbers
            .split('-')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn remove_leftovers_in(dir: &Path, prefix: &str) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if is_temp_name(&entry.file_name().to_string_lossy(), prefix)
            && entry.file_type().is_ok_and(|t| t.is_file())
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Removes working copies of a killed start. They are as large as the catalog and hold the keys
/// that backups leave out. Only the holder of the instance lock may do this: nobody else can
/// be using them then.
pub fn remove_leftovers(path: &Path, _lock: &InstanceLock) {
    if let Ok(path) = path.canonicalize() {
        let prefix = temp_prefix(&path);
        remove_leftovers_in(parent(&path), &prefix);
        remove_leftovers_in(&parent(&path).join(repository::BACKUP_DIR_NAME), &prefix);
    }
}

/// A private database file next to the catalog, removed again with its side files.
struct TempCatalog(PathBuf);
impl TempCatalog {
    fn new(dir: &Path, catalog: &Path) -> Result<Self, DbError> {
        let prefix = temp_prefix(catalog);
        remove_leftovers_in(dir, &prefix);
        crate::safe_file::create_private_temp(dir, &prefix, ".db")
            .map(|(path, _)| Self(path))
            .map_err(|e| other(explain_io(dir, &e)))
    }
}
impl Drop for TempCatalog {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        for suffix in SIDECARS {
            let _ = std::fs::remove_file(with_suffix(&self.0, suffix));
        }
    }
}

fn quick_check(conn: &Connection) -> Result<(), DbError> {
    let result: String = conn
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(explain_sqlite)?;
    if result == "ok" {
        Ok(())
    } else {
        Err(other(format!("Datenbank ist beschädigt ({result})")))
    }
}

fn row_counts(conn: &Connection) -> Result<Vec<Option<i64>>, DbError> {
    COUNTED
        .iter()
        .map(|table| {
            if !has_table(conn, table)? {
                return Ok(None);
            }
            Ok(Some(conn.query_row(
                &format!("SELECT count(*) FROM {table}"),
                [],
                |r| r.get(0),
            )?))
        })
        .collect()
}

/// `conn` must be sound, at `version`, and hold every row counted before.
fn check_copy(conn: &Connection, version: i64, before: &[Option<i64>]) -> Result<(), DbError> {
    quick_check(conn)?;
    let found: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let after = row_counts(conn)?;
    let same = before
        .iter()
        .zip(&after)
        .all(|(before, after)| before.is_none() || before == after);
    if found != version || !same {
        return Err(other(format!(
            "Prüfung fehlgeschlagen (Schema {found} statt {version}, Zeilen {before:?} -> {after:?})"
        )));
    }
    Ok(())
}

/// Copies the whole database in one transaction of the target.
fn copy_database(from: &Connection, to: &mut Connection) -> Result<(), DbError> {
    use rusqlite::backup::{Backup, StepResult};
    match Backup::new(from, to)?.step(-1)? {
        StepResult::Done => Ok(()),
        _ => Err(other("Datenbank ist gesperrt")),
    }
}

fn open_existing(path: &Path) -> Result<Connection, DbError> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?)
}

/// Creates the catalog under a name that must be free. It appears only when it is complete, so
/// an interrupted start leaves no half catalog behind. The caller holds the instance lock.
pub fn create_catalog(path: &Path, _lock: &InstanceLock) -> Result<(), DbError> {
    let dir = parent(path);
    let temp = TempCatalog::new(dir, path)?;
    let mut conn = open_existing(&temp.0)?;
    repository::init(&mut conn)?;
    check_copy(&conn, migrations::CURRENT_SCHEMA_VERSION, &[])?;
    conn.close().map_err(|(_, e)| e)?;
    crate::file_rename::rename_no_replace(&temp.0, path)
        .and_then(|()| sync_dir(dir))
        .map_err(|e| other(explain_io(path, &e)))
}

/// Recovers an unfinished transaction and brings an older catalog to this build's schema;
/// `None` when it was current already. The caller holds the instance lock.
///
/// Migration steps commit one by one, so they run on a copy: a failing step would otherwise
/// leave a state between two versions, and repeated starts would push the backup of the real
/// original out of the rotation. The result then replaces the content of the original in one
/// SQLite transaction, which keeps the file itself (owner, link, bind mount) and is rolled back
/// by SQLite after a crash.
pub fn upgrade_catalog(path: &Path, _lock: &InstanceLock) -> Result<Option<Upgrade>, DbError> {
    upgrade_with(path, || {})
}

/// `before_takeover` lets tests make exactly the last step fail.
fn upgrade_with(path: &Path, before_takeover: impl Fn()) -> Result<Option<Upgrade>, DbError> {
    let path = path
        .canonicalize()
        .map_err(|e| other(format!("Katalog nicht erreichbar: {e}")))?;
    let dir = parent(&path);
    let mut conn = open_existing(&path)?;
    // SQLite silently falls back to a read-only connection.
    if conn.is_readonly("main")? {
        return Err(other(explain_io(
            &path,
            &io::ErrorKind::PermissionDenied.into(),
        )));
    }
    conn.busy_timeout(Duration::from_secs(5))?;
    // Also keeps out programs that do not know the instance lock, until `conn` is closed.
    conn.query_row("PRAGMA locking_mode = EXCLUSIVE", [], |_| Ok(()))?;
    conn.execute_batch("BEGIN EXCLUSIVE; COMMIT;")
        .map_err(explain_sqlite)?;
    let from = match state_of(&conn)? {
        CatalogState::Outdated { from } => from,
        _ => return Ok(None),
    };
    let to = migrations::CURRENT_SCHEMA_VERSION;
    quick_check(&conn)?;
    let rows = row_counts(&conn)?;

    let unchanged = |step: &str, e: DbError| {
        other(format!(
            "{step} fehlgeschlagen, der Katalog bleibt unverändert auf Schema {from}: {e}"
        ))
    };
    let temp = TempCatalog::new(dir, &path)?;
    let work = (|| {
        let mut work = open_existing(&temp.0)?;
        copy_database(&conn, &mut work)?;
        repository::init(&mut work)?;
        check_copy(&work, to, &rows)?;
        Ok(work)
    })()
    .map_err(|e| unchanged("Aktualisierung (an einer Kopie)", e))?;

    // Written and checked under a temporary name: a crash leaves nothing that looks like a
    // backup and would push a good one out of the rotation.
    let backups = dir.join(repository::BACKUP_DIR_NAME);
    let backup = (|| {
        std::fs::create_dir_all(&backups).map_err(|e| other(explain_io(&backups, &e)))?;
        crate::safe_file::harden_permissions(&backups);
        let temp = TempCatalog::new(&backups, &path)?;
        crate::backup::write_copy(&conn, &temp.0).map_err(other)?;
        check_copy(&open_existing(&temp.0)?, from, &rows)?;
        // Windows flushes only a file that is open for writing.
        std::fs::OpenOptions::new()
            .write(true)
            .open(&temp.0)
            .and_then(|f| f.sync_all())
            .and_then(|()| crate::backup::publish_schema(&temp.0, &backups, from, to))
            .and_then(|published| {
                let synced = sync_dir(&backups).and_then(|()| sync_dir(dir));
                if synced.is_err() {
                    // The catalog is untouched; repeated starts must not pile up copies.
                    let _ = std::fs::remove_file(&published);
                }
                synced.map(|()| published)
            })
            .map_err(|e| other(explain_io(&backups, &e)))
    })()
    .map_err(|e| unchanged("Sicherung vor der Aktualisierung", e))?;

    before_takeover();
    let taken_over = copy_database(&work, &mut conn).and_then(|()| check_copy(&conn, to, &rows));
    if let Err(e) = taken_over {
        // SQLite has rolled the catalog back; then this copy is surplus, and repeated starts
        // must not fill the disk with more of them. In any doubt it stays.
        if check_copy(&conn, from, &rows).is_ok() {
            let _ = std::fs::remove_file(&backup);
            return Err(unchanged("Übernahme der Aktualisierung", e));
        }
        return Err(other(format!(
            "Übernahme der Aktualisierung fehlgeschlagen; Sicherung des alten Stands: {}: {e}",
            backup.display()
        )));
    }
    crate::backup::prune_after(&backups, &backup);
    conn.close().map_err(|(_, e)| e)?;
    Ok(Some(Upgrade { from, to, backup }))
}

#[cfg(test)]
#[path = "server_start_tests.rs"]
mod tests;
