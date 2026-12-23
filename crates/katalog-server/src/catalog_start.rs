//! Brings the catalog into a usable state before the server opens it: finishes an interrupted
//! restore, creates a missing catalog, upgrades an older one. This happens in read-only mode,
//! too: that mode limits what browsers may do, not the preparation of the server's own data.
use crate::config::Config;
use katalog_core::{
    db::{
        instance_lock::{InstanceLock, LockError},
        server_start::{self, CatalogState},
    },
    error_code::ErrorCode,
};
use std::path::{Path, PathBuf};

fn lock(db: &Path) -> Result<Option<InstanceLock>, String> {
    InstanceLock::from_env(db, "server").map_err(|e| match e {
        LockError::Io(e) => format!(
            "Katalogsperre nicht möglich: {}",
            server_start::explain_io(crate::restore_journal::parent(db), &e)
        ),
        e => e.to_string(),
    })
}

/// Files and folders that only exist where a catalog has been in use. Without the catalog they
/// mean that it was lost or lies elsewhere; an empty one would hide that.
fn remains(config: &Config) -> Result<Option<PathBuf>, String> {
    let db_name = config
        .db_path
        .file_name()
        .ok_or("KATALOG_DB nennt keine Datei")?
        .to_string_lossy()
        .into_owned();
    let db_dir = crate::restore_journal::parent(&config.db_path);
    let auth_dir = crate::restore_journal::parent(&config.auth_file);
    let in_db_dir = |name: &str| {
        ["-journal", "-wal", "-shm"]
            .iter()
            .any(|suffix| name == format!("{db_name}{suffix}"))
            // The desktop app's fallback copy, left alone if a restore there was interrupted.
            || name.starts_with(&format!("{db_name}.bak-"))
            || [".bak-", ".restore-new-", ".restore-discarded-"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            || ["update-backups", "backups", "trash"].contains(&name)
    };
    let in_auth_dir = |name: &str| ["web-fsops.json", "web-uploads.json"].contains(&name);
    let find = |dir: &Path, matches: &dyn Fn(&str) -> bool| {
        let unreadable = |e: std::io::Error| {
            format!(
                "Ordner {} nicht lesbar ({e}); es wird kein Katalog angelegt",
                dir.display()
            )
        };
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(unreadable(e)),
        };
        for entry in entries {
            let entry = entry.map_err(unreadable)?;
            if matches(&entry.file_name().to_string_lossy()) {
                return Ok(Some(entry.path()));
            }
        }
        Ok(None)
    };
    Ok(match find(db_dir, &in_db_dir)? {
        None => find(auth_dir, &in_auth_dir)?,
        found => found,
    })
}

fn remains_error(db: &Path, found: &Path) -> String {
    format!(
        "Katalog {} fehlt, aber {} zeigt, dass es hier schon einen gab. Es wird kein leerer Katalog angelegt: Datei zurückholen (Sicherungen: update-backups, backups) oder KATALOG_DB prüfen; für einen Neuanfang diese Reste wegräumen.",
        db.display(),
        found.display()
    )
}

/// The folder may be missing in a fresh volume, but not the volume itself: a folder created
/// directly below `/` would vanish with the container, and the catalog with it.
fn create_folder(db: &Path) -> Result<(), String> {
    let dir = crate::restore_journal::parent(db);
    let absolute = std::path::absolute(dir).map_err(|e| server_start::explain_io(dir, &e))?;
    if absolute.is_dir() {
        return Ok(());
    }
    let existing = absolute.ancestors().find(|p| p.symlink_metadata().is_ok());
    if existing.is_none_or(|p| p.parent().is_none()) {
        return Err(format!(
            "Katalog {} fehlt und sein Datenordner auch. Ist der Ordner (im Container: /config) eingehängt?",
            db.display()
        ));
    }
    std::fs::create_dir_all(&absolute).map_err(|e| server_start::explain_io(&absolute, &e))?;
    katalog_core::safe_file::harden_permissions(&absolute);
    Ok(())
}

pub(crate) fn prepare(config: &Config) -> Result<Option<InstanceLock>, String> {
    let db = &config.db_path;
    let recovery_failed = |_: std::io::Error| ErrorCode::RestoreRecoveryFailed.as_str().to_string();
    let pending = crate::restore_journal::pending(config).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            let folder = crate::restore_journal::parent(&config.auth_file);
            return server_start::explain_io(folder, &e);
        }
        recovery_failed(e)
    })?;
    let state = || {
        server_start::catalog_state(db).map_err(|e| {
            format!(
                "Katalog {} kann nicht verwendet werden: {e}. Es wurde nichts verändert.",
                db.display()
            )
        })
    };
    let mut seen = false;
    if pending {
        crate::restore_journal::check(config)?;
    } else {
        // Refuse what cannot be used before a lock file is left next to it.
        seen = state()? != CatalogState::Missing;
        if !seen {
            if let Some(found) = remains(config)? {
                return Err(remains_error(db, &found));
            }
            if std::env::var_os("KATALOG_LOCK").is_none_or(|v| v != "off") {
                create_folder(db)?;
                // The folder is there now, so links in the paths can be resolved for real.
                crate::config::validate_password_path(Some(db), &config.auth_file)?;
            }
        }
    }
    let held = lock(db)?;
    // Decide only now: until it released the lock, another process may have finished the work
    // or left an unfinished restore behind.
    crate::restore_journal::recover(config)?;
    if let Some(guard) = &held {
        server_start::remove_leftovers(db, guard);
    }
    let now = state()?;
    if now == CatalogState::Current {
        return Ok(held);
    }
    let Some(guard) = &held else {
        return Err(format!(
            "Katalog {} muss angelegt, wiederhergestellt oder aktualisiert werden. Mit KATALOG_LOCK=off geschieht das nicht, weil ein zweites Programm gleichzeitig zugreifen könnte: einmal ohne KATALOG_LOCK=off starten.",
            db.display()
        ));
    };
    match now {
        CatalogState::Current => {}
        CatalogState::Missing => {
            if seen {
                return Err(format!(
                    "Katalog {} ist während des Starts verschwunden. Es wird kein leerer Katalog angelegt.",
                    db.display()
                ));
            }
            // Another process may have left remains while this one waited.
            if let Some(found) = remains(config)? {
                return Err(remains_error(db, &found));
            }
            server_start::create_catalog(db, guard).map_err(|e| {
                format!("Katalog {} konnte nicht angelegt werden: {e}", db.display())
            })?;
            eprintln!("Neuer, leerer Katalog angelegt: {}", db.display());
        }
        state @ (CatalogState::Outdated { .. } | CatalogState::NeedsRecovery) => {
            if let CatalogState::Outdated { from } = state {
                eprintln!(
                    "Katalog {} wird von Schema {from} auf {} aktualisiert; vorher wird eine Sicherung angelegt. Bitte nicht unterbrechen.",
                    db.display(),
                    katalog_core::db::migrations_current_version()
                );
            } else {
                eprintln!(
                    "Katalog {}: abgebrochener Schreibvorgang wird zurückgenommen.",
                    db.display()
                );
            }
            let upgrade = server_start::upgrade_catalog(db, guard)
                .map_err(|e| format!("Katalog {} nicht aktualisiert: {e}", db.display()))?;
            if let Some(done) = upgrade {
                eprintln!(
                    "Katalog von Schema {} auf {} aktualisiert. Sicherung des alten Stands: {}",
                    done.from,
                    done.to,
                    done.backup.display()
                );
            }
        }
    }
    Ok(held)
}
