//! Catalog backup as a ZIP: the same archive layout the desktop app writes
//! (`catalog.db` + `settings.json`) in the same entry layout. Whether the desktop
//! import accepts it depends on that machine (platform, paths, schema version,
//! size limit), see the hint in the web UI. Model files are not part of it.
use std::{fs::File, io, path::Path};

use rusqlite::Connection;

/// Entry names the desktop import looks up by name.
pub const DB_ENTRY: &str = "catalog.db";
pub const SETTINGS_ENTRY: &str = "settings.json";

/// Web exports cannot read browser preferences; null entries preserve the archive format.
pub fn settings_json() -> String {
    serde_json::to_string(
        &crate::ui_settings::BACKUP_KEYS
            .iter()
            .map(|key| (*key, None::<String>))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap()
}

/// Size of the database as SQLite reports it (pages * page size); the basis for
/// the free-space check before a snapshot is taken.
pub fn database_bytes(conn: &Connection) -> Result<u64, String> {
    let pages: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    Ok((pages.max(0) as u64).saturating_mul(page_size.max(0) as u64))
}

/// Pause between attempts when another connection holds a conflicting lock.
const BUSY_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);
/// About ten seconds of waiting in total, then the export fails instead of spinning.
const BUSY_ATTEMPTS: u32 = 200;

/// Copies the database into `dest` (an existing, empty file) with SQLite's online
/// backup API. A raw file copy could catch a half-written state. One backup step
/// covers the whole database inside a single read transaction, so the copy is
/// consistent. In rollback-journal mode (the catalog's mode) that read lock keeps
/// other connections from committing until the step ends: the caller must make
/// sure no writer of this process competes meanwhile, e.g. by holding the mutex
/// of the write connection while copying (or by copying through that connection).
pub fn snapshot(conn: &Connection, dest: &Path) -> Result<(), String> {
    snapshot_with(conn, dest, BUSY_ATTEMPTS, BUSY_PAUSE)
}

fn snapshot_with(
    conn: &Connection,
    dest: &Path,
    attempts: u32,
    pause: std::time::Duration,
) -> Result<(), String> {
    use rusqlite::backup::StepResult;
    let mut target = Connection::open(dest).map_err(|e| e.to_string())?;
    let backup = rusqlite::backup::Backup::new(conn, &mut target).map_err(|e| e.to_string())?;
    for _ in 0..attempts {
        match backup.step(-1).map_err(|e| e.to_string())? {
            StepResult::Done => {
                drop(backup);
                // The copy leaves the machine (web server, other computer): no secrets in it.
                crate::db::scrub_secrets(&target).map_err(|e| e.to_string())?;
                drop(target);
                return Ok(());
            }
            // A contended lock is retried after a pause, never in a tight loop.
            StepResult::Busy | StepResult::Locked => std::thread::sleep(pause),
            StepResult::More => {}
            _ => {}
        }
    }
    Err("database stayed locked".into())
}

// Keep the OS error intact through start_file and finish. Wrapping ZipError
// in io::Error::other hides both raw_os_error() and the original kind.
fn zip_error(error: zip::result::ZipError) -> io::Error {
    match error {
        zip::result::ZipError::Io(e) => e,
        other => io::Error::other(other),
    }
}

/// Writes the backup archive into `out` and hands the file back. The database
/// is streamed from `db_file`, never loaded into memory as a whole.
pub fn write_zip(db_file: &Path, settings_json: &str, out: File) -> io::Result<File> {
    use io::Write;
    let mut source = File::open(db_file)?;
    let size = source.metadata()?.len();
    let mut zip = zip::ZipWriter::new(out);
    // Without the flag the writer cannot represent an entry beyond 4 GiB.
    let options = zip::write::SimpleFileOptions::default().large_file(size >= u64::from(u32::MAX));
    zip.start_file(DB_ENTRY, options).map_err(zip_error)?;
    io::copy(&mut source, &mut zip)?;
    zip.start_file(SETTINGS_ENTRY, zip::write::SimpleFileOptions::default())
        .map_err(zip_error)?;
    zip.write_all(settings_json.as_bytes())?;
    zip.finish().map_err(zip_error)
}

// Match only safe_file::create_private_temp's canonical decimal fields.
fn temp_pid(name: &str, prefix: &str) -> Option<u32> {
    let fields = name.strip_prefix(prefix)?.strip_suffix(".tmp")?;
    let mut parts = fields.split('-');
    let pid = parts.next()?.parse::<u32>().ok()?;
    let nanos = parts.next()?.parse::<u128>().ok()?;
    let attempt = parts.next()?.parse::<u8>().ok()?;
    (pid > 0 && attempt < 16 && fields == format!("{pid}-{nanos}-{attempt}")).then_some(pid)
}

/// Removes this target's temp files that provably have no writer any more.
fn prune_temps(parent: &Path, base: &str) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    let prefix = format!(".{base}.");
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| temp_pid(n, &prefix))
        else {
            continue;
        };
        if entry.file_type().is_ok_and(|t| t.is_file()) && abandoned(&entry.path(), pid) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// No write for so long that no computer can still be working on the file.
fn untouched(meta: &std::fs::Metadata) -> bool {
    const QUIET: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
    meta.modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age >= QUIET)
}

/// The process ID only speaks for this computer. The file may belong to another
/// one that writes to the same share, so its age has to agree. Locks would not
/// help: older versions take none, and shares do not pass them on reliably.
#[cfg(unix)]
fn abandoned(path: &Path, pid: u32) -> bool {
    let Ok(owner) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only checks whether the process exists.
    let gone = unsafe { libc::kill(owner, 0) } != 0
        && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    gone && std::fs::symlink_metadata(path).is_ok_and(|m| untouched(&m))
}

#[cfg(windows)]
fn abandoned(path: &Path, _pid: u32) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_SHARE_DELETE only: the open fails while any computer has the file open
    // for writing. A finished archive is closed shortly before its rename, but it
    // is never empty.
    std::fs::OpenOptions::new()
        .write(true)
        .share_mode(4)
        .open(path)
        .and_then(|file| file.metadata())
        .is_ok_and(|m| m.len() == 0 || untouched(&m))
}

/// Writes the backup archive to `dest` via a private temp file next to it and renames it into
/// place only when complete: never a partial archive at the destination. The temp name is
/// unpredictable and created exclusively, so a symlink planted under a guessable name cannot
/// redirect the write. The archive file is closed before the rename (Windows refuses to
/// replace a file that is still open).
pub fn write_zip_atomically(db_file: &Path, settings_json: &str, dest: &Path) -> io::Result<()> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let base = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (tmp_path, file) =
        crate::safe_file::create_private_temp(parent, &format!(".{base}"), ".tmp")?;
    // Only once the folder has proved reachable and writable.
    if dest.file_name().is_some_and(|n| n.to_str().is_some()) {
        prune_temps(parent, &base);
    }
    let written = (|| {
        crate::safe_file::sync_at(write_zip(db_file, settings_json, file)?, &tmp_path)?;
        std::fs::rename(&tmp_path, dest)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db, unique_test_dir};
    use std::io::Read;

    #[test]
    fn zip_errors_keep_the_native_code() {
        for code in [53, 59, 112, 1231] {
            let e = zip_error(zip::result::ZipError::Io(io::Error::from_raw_os_error(
                code,
            )));
            assert_eq!(e.raw_os_error(), Some(code));
        }
    }

    #[test]
    fn next_backup_prunes_only_abandoned_temps_for_this_target() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let dest = dir.join("sicherung.zip");
        let db = dir.join("catalog.db");
        std::fs::write(&db, b"db").unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 3600);
        let write = |name: &str, time| {
            std::fs::write(dir.join(name), b"part").unwrap();
            let file = File::options().write(true).open(dir.join(name)).unwrap();
            file.set_modified(time).unwrap();
        };
        let stale = ".sicherung.zip.2147483646-1798598001298072300-0.tmp";
        write(stale, old);
        // Another computer on the same share: its process ID means nothing here
        // and an older version holds no lock.
        let foreign = ".sicherung.zip.2147483646-1798598001298072300-1.tmp";
        write(foreign, std::time::SystemTime::now());
        // A stalled writer in this very process.
        let (active, writer) =
            crate::safe_file::create_private_temp(dir, ".sicherung.zip", ".tmp").unwrap();
        writer.set_modified(old).unwrap();
        let others = [
            ".other.zip.2147483646-123-0.tmp",
            ".sicherung.zip.0123-4-0.tmp",
            ".sicherung.zip.2147483646-4-16.tmp",
            ".sicherung.zip.2147483646-4-0.tmp.save",
            ".sicherung.zip.2147483646-4-0-0.tmp",
            ".sicherung.zip.2147483646-x-0.tmp",
        ];
        for name in others {
            write(name, old);
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&db, dir.join(".sicherung.zip.2147483646-123-1.tmp")).unwrap();
        write_zip_atomically(&db, "{}", &dest).unwrap();
        assert!(!dir.join(stale).exists());
        assert!(dir.join(foreign).exists());
        assert!(active.exists());
        for name in others {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), b"part", "{name}");
        }
        #[cfg(unix)]
        assert!(dir.join(".sicherung.zip.2147483646-123-1.tmp").is_symlink());
    }

    fn seeded(dir: &Path) -> (std::path::PathBuf, Connection) {
        let path = dir.join("catalog.db");
        let conn = db::connect(&path).unwrap();
        db::test_insert_minimal_file(&conn, "/models/a.stl", None).unwrap();
        db::test_insert_minimal_file(&conn, "/models/b.stl", None).unwrap();
        (path, conn)
    }

    fn empty_target(dir: &Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        File::create(&path).unwrap();
        path
    }

    const TV_KEY: &str = "TVKEY-0123456789-abcdefghijkl";

    fn seed_key(conn: &Connection) {
        db::thingiverse::set_enabled(conn, true).unwrap();
        db::thingiverse::set_token(conn, &crate::thingiverse::Token::parse(TV_KEY).unwrap())
            .unwrap();
    }

    fn holds_key(path: &Path) -> bool {
        let bytes = std::fs::read(path).unwrap();
        bytes.windows(TV_KEY.len()).any(|w| w == TV_KEY.as_bytes())
    }

    #[test]
    fn the_web_export_never_carries_the_api_key() {
        let dir = unique_test_dir("export-no-key");
        let (path, writer) = seeded(&dir);
        seed_key(&writer);
        assert!(
            holds_key(&path),
            "precondition: the working database holds the key"
        );
        let reader = db::open_read_only(&path).unwrap();
        let dest = empty_target(&dir, "out.db");
        snapshot(&reader, &dest).unwrap();
        assert!(!holds_key(&dest), "the key is in the bytes of the export");
        let copy = Connection::open(&dest).unwrap();
        assert!(db::thingiverse::get_token(&copy).unwrap().is_none());
        assert!(db::thingiverse::get_enabled(&copy).unwrap());
        assert!(holds_key(&path), "the working database keeps its key");
    }

    #[test]
    fn the_web_export_never_carries_a_printer_api_key() {
        const PRINTER_KEY: &str = "PRKEY0123456789abcdef0123456789";
        let dir = unique_test_dir("export-no-printer-key");
        let (path, writer) = seeded(&dir);
        writer
            .execute(
                "INSERT INTO printers (id, name, position) VALUES (1, 'Sovol SV08', 0)",
                [],
            )
            .unwrap();
        let key = crate::printer_link::api_key::ApiKey::parse(PRINTER_KEY).unwrap();
        db::printer_link::save_connection_after_test(
            &writer,
            1,
            "moonraker",
            "192.168.1.60",
            Some(&key),
            "",
            "",
            1.0,
        )
        .unwrap();
        let holds = |p: &Path| {
            std::fs::read(p)
                .unwrap()
                .windows(PRINTER_KEY.len())
                .any(|w| w == PRINTER_KEY.as_bytes())
        };
        assert!(
            holds(&path),
            "precondition: the working database holds the key"
        );
        let reader = db::open_read_only(&path).unwrap();
        let dest = empty_target(&dir, "out.db");
        snapshot(&reader, &dest).unwrap();
        assert!(!holds(&dest), "the key is in the bytes of the export");
        let copy = Connection::open(&dest).unwrap();
        let connection = db::printer_link::get_connection(&copy, 1).unwrap().unwrap();
        assert!(!connection.has_api_key);
        assert_eq!(connection.address, "192.168.1.60");
        assert!(holds(&path), "the working database keeps its key");
    }

    #[test]
    fn snapshot_is_a_complete_valid_catalog_with_the_same_schema_version() {
        let dir = unique_test_dir("export-snapshot");
        let (path, writer) = seeded(&dir);
        let dimensions = r#"[{"number":1,"name":"lithophane","dimensionsMm":[144,108,2.5]}]"#;
        writer
            .execute("UPDATE files SET plate_dimensions_json = ?1", [dimensions])
            .unwrap();
        let reader = db::open_read_only(&path).unwrap();
        let dest = empty_target(&dir, "out.db");
        snapshot(&reader, &dest).unwrap();

        let copy = Connection::open(&dest).unwrap();
        let check: String = copy
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(check, "ok");
        let version: i64 = copy
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, db::migrations_current_version());
        let files: i64 = copy
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
            .unwrap();
        assert_eq!(files, 2);
        let dimensions_copy: String = copy
            .query_row("SELECT plate_dimensions_json FROM files LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(dimensions_copy, dimensions);
        // The desktop import rejects foreign code in the schema.
        let foreign: i64 = copy
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type IN ('trigger','view') OR sql LIKE 'CREATE VIRTUAL TABLE%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(foreign, 0);
        // Tables the desktop import requires.
        for (table, column) in [
            ("files", "trash_path"),
            ("files", "plate_dimensions_json"),
            ("folders", "path"),
            ("app_settings", "value"),
            ("printer_connections", "address"),
            ("file_print_info", "reader_version"),
            ("file_print_plates", "print_seconds"),
            ("disk_sync_known_copies", "content_hash"),
        ] {
            let found: i64 = copy
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name='{column}'"
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(found, 1, "{table}.{column}");
        }
        // Windows cannot remove a folder that holds an open database.
        drop((copy, reader, writer));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn snapshot_stays_consistent_while_another_connection_writes_in_wal_mode() {
        consistent_while_writing(true);
    }

    #[test]
    fn snapshot_stays_consistent_while_another_connection_writes_in_rollback_mode() {
        consistent_while_writing(false);
    }

    fn consistent_while_writing(wal: bool) {
        let dir = unique_test_dir("export-concurrent");
        let path = dir.join("live.db");
        let writer = Connection::open(&path).unwrap();
        if wal {
            writer.pragma_update(None, "journal_mode", "WAL").unwrap();
        }
        writer
            .busy_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        writer.execute_batch("CREATE TABLE a(n INTEGER); CREATE TABLE b(n INTEGER); INSERT INTO a VALUES (0); INSERT INTO b VALUES (0);").unwrap();
        // Rollback mode: like the server, writer and copy take turns on one mutex.
        let gate = std::sync::Arc::new(std::sync::Mutex::new(()));
        let writer_gate = gate.clone();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut writer = writer;
            let mut n = 1;
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                {
                    let _turn = (!wal).then(|| writer_gate.lock().unwrap());
                    // Both rows or neither: a torn snapshot would show different counts.
                    let tx = writer.transaction().unwrap();
                    tx.execute("INSERT INTO a VALUES (?1)", [n]).unwrap();
                    tx.execute("INSERT INTO b VALUES (?1)", [n]).unwrap();
                    tx.commit().unwrap();
                }
                // std mutexes are unfair; without a pause the copy would never get its turn.
                std::thread::sleep(std::time::Duration::from_micros(300));
                n += 1;
            }
            n
        });
        let reader =
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        for round in 0..10 {
            let dest = empty_target(&dir, &format!("out{round}.db"));
            {
                let _turn = (!wal).then(|| gate.lock().unwrap());
                snapshot(&reader, &dest).unwrap();
            }
            let copy = Connection::open(&dest).unwrap();
            let counts: (i64, i64) = copy
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM a), (SELECT COUNT(*) FROM b)",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(counts.0, counts.1, "round {round}");
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        // Joining drops the writer, which the thread owns.
        assert!(thread.join().unwrap() > 1);
        // Windows cannot remove a folder that holds an open database.
        drop(reader);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn zip_has_the_desktop_entry_layout_and_the_database_round_trips() {
        let dir = unique_test_dir("export-zip");
        let (path, writer) = seeded(&dir);
        let reader = db::open_read_only(&path).unwrap();
        let snapshot_path = empty_target(&dir, "snap.db");
        snapshot(&reader, &snapshot_path).unwrap();
        let out = File::create(dir.join("backup.zip")).unwrap();
        write_zip(&snapshot_path, &settings_json(), out).unwrap();

        let mut archive =
            zip::ZipArchive::new(File::open(dir.join("backup.zip")).unwrap()).unwrap();
        let names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert_eq!(names, [DB_ENTRY, SETTINGS_ENTRY]);
        let mut bytes = Vec::new();
        archive
            .by_name(DB_ENTRY)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, std::fs::read(&snapshot_path).unwrap());
        assert!(bytes.starts_with(b"SQLite format 3\0"));
        let mut settings = String::new();
        archive
            .by_name(SETTINGS_ENTRY)
            .unwrap()
            .read_to_string(&mut settings)
            .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&settings).unwrap();
        for key in crate::ui_settings::BACKUP_KEYS {
            assert!(parsed[key].is_null(), "{key}");
        }
        // Windows cannot remove a folder that holds open files.
        drop((archive, reader, writer));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn locked_source_fails_after_the_bounded_attempts_with_pauses() {
        let dir = unique_test_dir("export-busy");
        let path = dir.join("live.db");
        let holder = Connection::open(&path).unwrap();
        holder
            .execute_batch("CREATE TABLE a(n INTEGER); INSERT INTO a VALUES (1);")
            .unwrap();
        // An exclusive writer keeps the reader out of the database file.
        holder.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let reader =
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        reader
            .busy_timeout(std::time::Duration::from_millis(0))
            .unwrap();
        let dest = empty_target(&dir, "out.db");
        let started = std::time::Instant::now();
        let result = snapshot_with(&reader, &dest, 4, std::time::Duration::from_millis(50));
        assert!(result.is_err());
        // Three pauses at least: no tight loop.
        assert!(
            started.elapsed() >= std::time::Duration::from_millis(150),
            "{:?}",
            started.elapsed()
        );
        holder.execute_batch("ROLLBACK").unwrap();
        snapshot_with(&reader, &dest, 4, std::time::Duration::from_millis(50)).unwrap();
        // Windows cannot remove a folder that holds an open database.
        drop((reader, holder));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn database_bytes_matches_page_geometry() {
        let conn = db::connect_in_memory().unwrap();
        let bytes = database_bytes(&conn).unwrap();
        assert!(bytes > 0 && bytes.is_multiple_of(512));
    }

    /// Moved from the desktop `backup` tests, now against the shared writer.
    #[cfg(unix)]
    #[test]
    fn backup_zip_ignores_a_planted_temp_symlink_and_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = unique_test_dir("backup_zip_symlink");
        let dest = dir.join("backup.zip");
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, b"KEEP").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("backup.zip.tmp")).unwrap();
        let db_file = dir.join("db.bin");
        std::fs::write(&db_file, b"DB").unwrap();

        write_zip_atomically(&db_file, "{}", &dest).unwrap();

        assert_eq!(std::fs::read(&victim).unwrap(), b"KEEP");
        assert_eq!(
            std::fs::metadata(&dest).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
        assert_eq!(zip.len(), 2);
        assert_eq!(zip.by_name("catalog.db").unwrap().size(), 2);
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".tmp") && n != "backup.zip.tmp")
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    #[cfg(unix)]
    fn zip_on_share() {
        let dir = crate::unique_test_dir("share_zip");
        let db = dir.join("db");
        std::fs::write(&db, b"data").unwrap();
        let dest = dir.join("backup.zip");
        crate::safe_file::set_sync_errors(Some(libc::ENOTSUP), None);
        write_zip_atomically(&db, "{}", &dest).unwrap();
        zip::ZipArchive::new(File::open(dest).unwrap()).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn atomic_write_replaces_an_existing_target_leaves_no_temp_and_reads_back() {
        let dir = unique_test_dir("export_atomic");
        let (path, conn) = seeded(&dir);
        let snap = dir.join("snap.db");
        File::create(&snap).unwrap();
        snapshot(&conn, &snap).unwrap();
        let dest = dir.join("backup.zip");
        std::fs::write(&dest, b"old content").unwrap();
        let settings = r#"{"a":"1","b":null}"#;
        write_zip_atomically(&snap, settings, &dest).unwrap();

        let (db_bytes, stored) =
            crate::catalog_restore::read_catalog_archive(File::open(&dest).unwrap()).unwrap();
        assert_eq!(stored, settings);
        assert_eq!(db_bytes, std::fs::read(&snap).unwrap());
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(!names.iter().any(|n| n.ends_with(".tmp")), "{names:?}");

        // A missing destination folder fails and leaves nothing behind.
        let missing = dir.join("no-such-folder").join("backup.zip");
        assert!(write_zip_atomically(&snap, settings, &missing).is_err());
        assert!(!missing.exists());
        let _ = path;
    }
}
