//! Durable replacement decision. Before Installed recovery rolls back; afterwards
//! it finishes the new catalog's empty ledgers before opening any runtime.
use crate::config::Config;
use katalog_core::{error_code::ErrorCode, upload_fs::Directory};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::Path,
};

const NAME: &str = "web-restore.json";
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum Phase {
    Prepared,
    OldMoved,
    Installed,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub id: String,
    pub phase: Phase,
    /// File name of the catalog being replaced. Earlier versions did not write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db: Option<String>,
}
pub(crate) struct Files {
    pub db: Directory,
    pub auth: Directory,
    pub backups: Directory,
    pub db_name: String,
}
#[cfg(test)]
thread_local! {
    static CRASH_BEFORE_FINISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub(crate) fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
impl Files {
    pub fn open(config: &Config) -> io::Result<Self> {
        let journal = crate::config::restore_journal_path(&config.db_path, &config.auth_file)
            .map_err(io::Error::other)?;
        let db = Directory::open(&parent(&config.db_path).canonicalize()?)?;
        match db.mkdir("backups", 0o700) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
        let backups = db.open_dir("backups")?;
        Ok(Self {
            db,
            backups,
            auth: Directory::open(&parent(&journal).canonicalize()?)?,
            db_name: config
                .db_path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or(io::ErrorKind::InvalidInput)?
                .to_owned(),
        })
    }
    pub fn save(&self, record: &Record) -> io::Result<()> {
        atomic(&self.auth, NAME, &serde_json::to_vec(record)?)
    }
    pub fn reset_ledgers(&self) -> io::Result<()> {
        atomic(
            &self.auth,
            "web-fsops.json",
            br#"{"version":1,"intents":[],"folders":[]}"#,
        )?;
        atomic(
            &self.auth,
            "web-uploads.json",
            br#"{"entries":{},"jobs":{},"job_order":[]}"#,
        )
    }
    pub fn finish(&self) -> io::Result<()> {
        #[cfg(test)]
        if CRASH_BEFORE_FINISH.with(std::cell::Cell::get) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        self.auth.unlink(NAME)?;
        self.auth.sync()
    }
}
pub(crate) fn atomic(dir: &Directory, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = format!(
        ".restore-{}.part",
        crate::upload_store::random_id().map_err(|_| io::ErrorKind::Other)?
    );
    let result = (|| {
        let mut file = dir.create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        dir.rename(&tmp, name)?;
        dir.sync()
    })();
    if result.is_err() {
        let _ = dir.unlink(&tmp);
    }
    result
}
pub(crate) fn remove_if_exists(dir: &Directory, name: &str) -> io::Result<()> {
    match dir.unlink(name) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
fn exists(dir: &Directory, name: &str) -> io::Result<bool> {
    match dir.read(name) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
pub(crate) fn pending(config: &Config) -> io::Result<bool> {
    let parent = parent(&config.auth_file);
    match parent.canonicalize() {
        Ok(path) => exists(&Directory::open(&path)?, NAME),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
/// Finishes an interrupted restore, or explains why the start has to stop. Nothing has been
/// changed when it is refused, and no catalog file is ever overwritten.
pub(crate) fn recover(config: &Config) -> Result<(), String> {
    let Some(record) = check(config)? else {
        return Ok(());
    };
    Files::open(config)
        .and_then(|files| recover_record(&files, &record))
        .map_err(|e| failed(&e.to_string()))
}
fn failed(reason: &str) -> String {
    format!(
        "{}: Ein abgebrochenes Einspielen einer Sicherung kann nicht abgeschlossen werden. {reason}",
        ErrorCode::RestoreRecoveryFailed.as_str()
    )
}
/// The pending journal, if it certainly belongs to the configured catalog. Changes nothing, so it
/// can run before the lock is taken: that already writes to a file named after the catalog.
pub(crate) fn check(config: &Config) -> Result<Option<Record>, String> {
    if !pending(config).map_err(|e| failed(&e.to_string()))? {
        return Ok(None);
    }
    let journal = config.auth_file.with_file_name(NAME);
    let record = read_record(config)
        .map_err(|e| failed(&format!("Journal {} nicht lesbar: {e}.", journal.display())))?;
    refuse_doubtful(config, &record)
        .map_err(|reason| failed(&format!("{reason} Es wurde nichts verändert.")))?;
    Ok(Some(record))
}
fn read_record(config: &Config) -> io::Result<Record> {
    let auth = Directory::open(&parent(&config.auth_file).canonicalize()?)?;
    let record: Record = serde_json::from_reader(auth.read_private(NAME, 4096)?)?;
    if record.id.len() != 32 || !record.id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(record)
}
/// KATALOG_DB may have been changed since the crash, or the catalog replaced by hand. The random
/// id in the file names ties the journal to its folder, the recorded name to its catalog.
fn refuse_doubtful(config: &Config, record: &Record) -> Result<(), String> {
    let name = config
        .db_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("KATALOG_DB nennt keine Datei.")?;
    if let Some(expected) = record.db.as_deref().filter(|expected| *expected != name) {
        return Err(format!(
            "Es betrifft den Katalog {expected}, KATALOG_DB nennt aber {name}: zuerst einmal mit {expected} starten, danach den Namen ändern."
        ));
    }
    let dir = parent(&config.db_path);
    let present = |path: &Path| match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}.", path.display())),
    };
    let bak = dir.join(format!(".bak-{}", record.id));
    let snapshot = dir.join(format!("backups/restore-{}.db", record.id));
    let moved = present(&bak)?;
    let incoming = present(&dir.join(format!(".restore-new-{}", record.id)))?;
    // The snapshot is no proof: several data folders can share one backup folder.
    if !moved && !incoming {
        return Err(format!(
            "Im Ordner {} fehlt die zugehörige Datei {}. Entweder zeigt KATALOG_DB auf einen anderen Ordner als damals, oder die Datei wurde entfernt; dann {} dorthin kopieren, falls vorhanden.",
            dir.display(),
            bak.display(),
            snapshot.display()
        ));
    }
    let active = present(&config.db_path)?;
    if record.phase == Phase::Installed {
        return check_installed(&config.db_path);
    }
    let rollback = moved || record.phase == Phase::OldMoved || !active;
    // Without a name only the gap between the two renames is certain: the old catalog has been
    // moved away, the incoming one still has its temporary name and the target is free.
    if rollback && record.db.is_none() && (active || !incoming || !moved) {
        return Err(format!(
            "Das Journal {} stammt aus einer älteren Version und nennt keinen Katalognamen; ob {name} gemeint ist, ist unklar. Wurde KATALOG_DB seitdem geändert, zuerst mit dem früheren Wert starten. Sonst: Der Katalog von vor dem Einspielen liegt in {}. Entscheide selbst: Soll er wieder gelten, {name} (falls vorhanden) an einen anderen Ort verschieben und ihn unter diesem Namen dorthin kopieren; sonst {name} so lassen. Danach das Journal an einen anderen Ort verschieben und neu starten.",
            config.auth_file.with_file_name(NAME).display(),
            if moved { &bak } else { &snapshot }.display()
        ));
    }
    if rollback {
        for suffix in ["-journal", "-wal", "-shm"] {
            let side = dir.join(format!("{name}{suffix}"));
            if present(&side)? {
                return Err(format!(
                    "{} gehört zu einem anderen Stand des Katalogs und würde den zurückgeholten beschädigen: {name} und diese Datei zusammen an einen anderen Ort verschieben, dann neu starten.",
                    side.display()
                ));
            }
        }
    }
    Ok(())
}
/// An older schema is fine: the normal start upgrades it afterwards, with a backup.
fn check_installed(db: &Path) -> Result<(), String> {
    use katalog_core::db::server_start::{catalog_state, CatalogState};
    match catalog_state(db).map_err(|e| format!("{}: {e}.", db.display()))? {
        // A missing committed catalog is never replaced by an empty SQLite DB.
        CatalogState::Missing => Err(format!("{} fehlt.", db.display())),
        // Someone worked with it since; the start rolls the unfinished write back.
        CatalogState::NeedsRecovery => Ok(()),
        CatalogState::Current | CatalogState::Outdated { .. } => {
            let check = rusqlite::Connection::open_with_flags(
                db,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .and_then(|c| c.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0)))
            .map_err(|e| format!("{}: {e}.", db.display()))?;
            if check == "ok" {
                Ok(())
            } else {
                Err(format!("{} ist beschädigt ({check}).", db.display()))
            }
        }
    }
}
fn recover_record(files: &Files, record: &Record) -> io::Result<()> {
    let bak = format!(".bak-{}", record.id);
    let new = format!(".restore-new-{}", record.id);
    let discarded = format!(".restore-discarded-{}", record.id);
    if record.phase == Phase::Installed {
        files.reset_ledgers()?;
    } else {
        let moved = exists(&files.db, &bak)?;
        let active = exists(&files.db, &files.db_name)?;
        // Both there: an earlier recovery has put the old catalog back already.
        let done = active && exists(&files.db, &discarded)?;
        if !done && (moved || record.phase == Phase::OldMoved || !active) {
            if record.db.is_none() {
                // Once the catalog is back, a repeated run could not tell it from another one.
                files.save(&Record {
                    id: record.id.clone(),
                    phase: record.phase,
                    db: Some(files.db_name.clone()),
                })?;
            }
            // Keep the fallback until the journal removal is durable: recovery
            // itself may crash after restoring the active name.
            let mut input = if moved {
                files.db.read(&bak)?
            } else {
                files.backups.read(&format!("restore-{}.db", record.id))?
            };
            remove_if_exists(&files.db, &new)?;
            let mut output = files.db.create(&new)?;
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            if active {
                // Usually the incoming catalog, but it may have been used or replaced since.
                files
                    .db
                    .rename_noreplace(&files.db_name, &files.db, &discarded)?;
                files.db.sync()?;
                eprintln!(
                    "Abgebrochenes Einspielen zurückgenommen; der dabei vorgefundene Katalog liegt in {discarded}."
                );
            }
            files.db.rename_noreplace(&new, &files.db, &files.db_name)?;
        }
    }
    files.db.sync()?;
    files.finish()?;
    // Last, because until then this file ties the journal to the folder.
    remove_if_exists(&files.db, &new)
}

#[cfg(test)]
#[path = "restore_journal_tests.rs"]
mod recovery_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_recovery_every_phase_and_rename_gap() {
        for (phase, moved, installed) in [
            (Phase::Prepared, false, false),
            (Phase::Prepared, true, false),
            (Phase::OldMoved, true, false),
            (Phase::OldMoved, true, true),
            (Phase::Installed, true, true),
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../.target")
                .join(format!(
                    "restore-recovery-{}",
                    crate::upload_store::random_id().unwrap()
                ));
            std::fs::create_dir_all(path.join("backups")).unwrap();
            let path = path.canonicalize().unwrap();
            let files = Files {
                db: Directory::open(&path).unwrap(),
                auth: Directory::open(&path).unwrap(),
                backups: Directory::open(&path.join("backups")).unwrap(),
                db_name: "catalog.db".into(),
            };
            let record = Record {
                id: "0123456789abcdef0123456789abcdef".into(),
                phase,
                db: None,
            };
            let old = katalog_core::db::connect(&path.join("catalog.db")).unwrap();
            let new_path = path.join(".restore-new-0123456789abcdef0123456789abcdef");
            let new = katalog_core::db::connect(&new_path).unwrap();
            katalog_core::db::test_insert_minimal_file(&new, "/models/new.stl", None).unwrap();
            drop((old, new));
            atomic(&files.auth, "web-fsops.json", b"old pending intents").unwrap();
            files.save(&record).unwrap();
            if moved {
                files
                    .db
                    .rename("catalog.db", ".bak-0123456789abcdef0123456789abcdef")
                    .unwrap();
            }
            if installed {
                files
                    .db
                    .rename(
                        ".restore-new-0123456789abcdef0123456789abcdef",
                        "catalog.db",
                    )
                    .unwrap();
            }
            recover_record(&files, &record).unwrap();
            let restored = katalog_core::db::open_read_only(&path.join("catalog.db")).unwrap();
            assert_eq!(
                restored
                    .query_row("SELECT count(*) FROM files", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                if phase == Phase::Installed { 1 } else { 0 }
            );
            drop(restored);
            let ledger = std::fs::read(path.join("web-fsops.json")).unwrap();
            if phase == Phase::Installed {
                assert!(katalog_core::fsops::Journal::open(&path)
                    .unwrap()
                    .is_empty());
            } else {
                assert_eq!(ledger, b"old pending intents");
            }
            assert!(!path.join(NAME).exists());
            std::fs::remove_dir_all(path).unwrap();
        }
    }
    #[test]
    fn restore_recovery_falls_back_to_snapshot_without_bak() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.target")
            .join(format!(
                "restore-fallback-{}",
                crate::upload_store::random_id().unwrap()
            ));
        std::fs::create_dir_all(path.join("backups")).unwrap();
        let path = path.canonicalize().unwrap();
        let files = Files {
            db: Directory::open(&path).unwrap(),
            auth: Directory::open(&path).unwrap(),
            backups: Directory::open(&path.join("backups")).unwrap(),
            db_name: "catalog.db".into(),
        };
        let record = Record {
            id: "0123456789abcdef0123456789abcdef".into(),
            phase: Phase::OldMoved,
            db: None,
        };
        let backup = path.join("backups/restore-0123456789abcdef0123456789abcdef.db");
        drop(katalog_core::db::connect(&backup).unwrap());
        files.save(&record).unwrap();
        recover_record(&files, &record).unwrap();
        drop(katalog_core::db::open_read_only(&path.join("catalog.db")).unwrap());
        assert!(!path.join(NAME).exists());
        std::fs::remove_dir_all(path).unwrap();
    }
}
