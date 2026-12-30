//! Blocking import work; catalog locks only cover database access.
use super::*;
use crate::file_error::FileError;
use files::ImportDb;

fn scan_candidates<A: ArchiveTypes>(
    job: &ImportJob<A>,
    roots: &[PathBuf],
    limit: usize,
) -> Vec<(PathBuf, Option<PathBuf>)> {
    scan_candidates_observed(job, roots, limit, || {})
}

fn scan_candidates_observed<A: ArchiveTypes>(
    job: &ImportJob<A>,
    roots: &[PathBuf],
    limit: usize,
    mut observe: impl FnMut(),
) -> Vec<(PathBuf, Option<PathBuf>)> {
    fn visit<A: ArchiveTypes>(
        job: &ImportJob<A>,
        path: &Path,
        root: Option<&Path>,
        out: &mut Vec<(PathBuf, Option<PathBuf>)>,
        limit: usize,
        observe: &mut impl FnMut(),
    ) -> bool {
        if job.cancel.load(Ordering::Acquire) || out.len() >= limit {
            return false;
        }
        // Selection already supplied file paths. Validate those in the worker
        // before any filesystem probe, never traverse them as directories.
        if !job.confine_to.is_empty() {
            out.push((path.to_owned(), None));
            return true;
        }
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) => {
                let reason = if root.is_none()
                    && matches!(
                        job.source,
                        ImportSource::Folder
                            | ImportSource::FolderContents
                            | ImportSource::SetupAdopt
                    ) {
                    "sourceUnreachable"
                } else {
                    FileError::classify(&e).reason()
                };
                skip(job, path, reason);
                return true;
            }
        };
        if meta.is_symlink()
            || (meta.is_dir() && path.file_name().is_some_and(|n| n == ".katalog-papierkorb"))
            || (job.source == ImportSource::FolderContents
                && root.is_some()
                && files::is_ignored_import_path(path))
        {
            return true;
        }
        if meta.is_dir() {
            job.data.lock().unwrap().current = Some(path.to_string_lossy().into_owned());
            observe();
            let entries = match std::fs::read_dir(path) {
                Ok(entries) => entries,
                Err(e) => {
                    skip(
                        job,
                        path,
                        if root.is_none() && e.kind() == std::io::ErrorKind::NotFound {
                            "sourceUnreachable"
                        } else {
                            FileError::classify(&e).reason()
                        },
                    );
                    return true;
                }
            };
            let mut empty = true;
            for entry in entries {
                empty = false;
                match entry {
                    Ok(entry) => {
                        if !visit(
                            job,
                            &entry.path(),
                            Some(root.unwrap_or(path)),
                            out,
                            limit,
                            observe,
                        ) {
                            return false;
                        }
                    }
                    Err(e) => skip(job, path, FileError::classify(&e).reason()),
                }
            }
            if empty && root.is_none() {
                skip(job, path, "emptyFolder");
            }
        } else if root.is_none() || files::is_model_extension(path) {
            let folder_root = if job.source == ImportSource::FolderContents {
                None
            } else {
                root.map(Path::to_path_buf)
            };
            out.push((path.to_path_buf(), folder_root));
            let mut data = job.data.lock().unwrap();
            data.known = out.len();
            data.current = path.parent().map(|p| p.to_string_lossy().into_owned());
            drop(data);
            observe();
        } else if crate::archive::is_archive_path(path) && path.is_file() {
            // Count only archives the existing folder scan actually visits and skips.
            job.data.lock().unwrap().archives_skipped += 1;
        }
        true
    }
    let mut out = Vec::new();
    let mut complete = true;
    for root in roots {
        if !visit(job, root, None, &mut out, limit, &mut observe) {
            complete = false;
            break;
        }
    }
    let mut data = job.data.lock().unwrap();
    data.known = out.len() + data.groups.skipped.len();
    data.candidates = out
        .iter()
        .map(|(path, _)| path.to_string_lossy().into_owned())
        .collect();
    data.scan_complete = complete;
    data.current = None;
    if !complete {
        job.cancel.store(true, Ordering::Release);
    }
    out
}
fn confined_relative<'a>(path: &'a Path, root: &Path) -> Option<&'a Path> {
    let relative = crate::safe_file::strip_root(path, root).ok()?;
    relative
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        .then_some(relative)
}

/// Check confinement before reading and again before moving. Only a missing normal
/// component below an allowed root counts as deleted, never a link or traversal.
fn check_confinement(path: &Path, roots: &[PathBuf]) -> Result<(), &'static str> {
    check_confinement_with(path, roots, |p| std::fs::symlink_metadata(p)).map_err(|e| e.reason)
}

#[derive(Debug, PartialEq)]
struct ConfinementFailure {
    reason: &'static str,
    // Preserve the existing cleanup decision independently of the displayed reason.
    missing_under_any_root: bool,
}

fn check_confinement_with(
    path: &Path,
    roots: &[PathBuf],
    metadata: impl Fn(&Path) -> std::io::Result<std::fs::Metadata>,
) -> Result<(), ConfinementFailure> {
    if roots.is_empty() {
        return Ok(());
    }
    // Any allowed root can admit the file. On rejection, report the first containing root.
    let mut reason = None;
    let mut missing_under_any_root = false;
    'roots: for root in roots {
        let Some(relative) = confined_relative(path, root) else {
            continue;
        };
        let mut current = root.clone();
        for component in relative.components() {
            current.push(component);
            match metadata(&current) {
                Ok(meta) if !meta.file_type().is_symlink() => {}
                Ok(_) => {
                    reason.get_or_insert("unsafe");
                    continue 'roots;
                }
                Err(e) => {
                    let mut cause = FileError::classify(&e);
                    if cause == FileError::Missing {
                        if root.is_dir() {
                            missing_under_any_root = true;
                        } else {
                            cause = FileError::Offline;
                        }
                    }
                    reason.get_or_insert(cause.reason());
                    continue 'roots;
                }
            }
        }
        let resolved = root
            .canonicalize()
            .and_then(|base| path.canonicalize().map(|p| p.starts_with(base)));
        match resolved {
            Ok(true) => return Ok(()),
            Ok(false) => reason.get_or_insert("unsafe"),
            Err(e) => reason.get_or_insert(FileError::classify(&e).reason()),
        };
    }
    Err(ConfinementFailure {
        reason: reason.unwrap_or("unsafe"),
        missing_under_any_root,
    })
}

// ImportReader receives stringified I/O errors from the file readers.
fn unreachable_read(message: &str) -> bool {
    matches!(
        FileError::from_message(message),
        Some(FileError::Offline | FileError::Other)
    ) || message == "storageOffline"
}

pub(super) fn skip<A: ArchiveTypes>(job: &ImportJob<A>, path: &Path, reason: &str) {
    job.data.lock().unwrap().groups.skipped.push(SkippedEntry {
        path: path.to_string_lossy().into_owned(),
        reason: reason.into(),
    });
}
fn flush_models<A: ArchiveTypes>(
    job: &ImportJob<A>,
    database: &mut impl files::ImportDb,
    batch: &mut Vec<files::PendingImport>,
    imported: &mut Vec<ModelFileDto>,
    rename_paths: &HashSet<String>,
) -> CmdResult<()> {
    let mut local = files::empty_import_result();
    let mut duplicates = Vec::new();
    let result = files::store_batch_detailed(
        database,
        batch,
        &mut local,
        files::ImportMode::Batched,
        &mut duplicates,
    );
    let mut data = job.data.lock().unwrap();
    for file in &local.imported {
        if job.placement_required || rename_paths.contains(&file.path) {
            data.groups.imported_not_placed.push(NotPlacedEntry {
                path: file.path.clone(),
                file_id: file.id.clone(),
                reason: "jobFailed".into(),
            });
        } else {
            data.groups.imported.push(ImportedEntry {
                path: file.path.clone(),
                file_id: file.id.clone(),
                folder_id: (!file.folder_id.is_empty()).then(|| file.folder_id.clone()),
                saved_as: None,
            });
        }
    }
    for file in &local.skipped {
        data.groups.skipped.push(SkippedEntry {
            path: file.path.clone(),
            reason: "failed".into(),
        });
    }
    data.groups.duplicate.extend(duplicates);
    data.in_flight = 0;
    imported.extend(local.imported);
    result
}

/// Capture before storing a batch so cleanup can distinguish revived rows.
pub fn last_import_id(conn: &Connection) -> CmdResult<i64> {
    conn.query_row("SELECT COALESCE(MAX(id), 0) FROM files", [], |r| r.get(0))
        .map_err(|e| format!("database: {e}").into())
}

/// A concurrent move or trash operation may already have changed the catalog row.
/// A row older than this import was brought back by it and goes back to "removed", keeping its data.
pub fn discard_missing_import(
    conn: &mut Connection,
    file: &ModelFileDto,
    last_old_id: i64,
) -> CmdResult<()> {
    let id = file.id.parse().unwrap();
    let tx = conn.transaction().map_err(|e| format!("database: {e}"))?;
    if db::get_file(&tx, id)?.is_some_and(|row| row.path == file.path && row.deleted_at.is_none()) {
        if id <= last_old_id {
            crate::model_trash::delete_missing_file(&tx, id)?;
        } else {
            db::delete_file(&tx, id)?;
        }
    }
    tx.commit().map_err(|e| format!("database: {e}"))?;
    Ok(())
}

pub fn run_models<A: ArchiveTypes>(
    service: &ImportJobs<A>,
    job: &ImportJob<A>,
    database: &mut impl files::ImportDb,
    roots: &[PathBuf],
    sensitive: &[PathBuf],
) -> CmdResult<()> {
    let mut configured = files::ConfiguredDb {
        db: database,
        options: job.options.clone(),
    };
    let database = &mut configured;
    // A mount can be replaced by an empty local directory between scan and move.
    #[cfg(unix)]
    let source_devices: Vec<_> = job
        .confine_to
        .iter()
        .map(|root| {
            use std::os::unix::fs::MetadataExt;
            (root, root.metadata().ok().map(|m| (m.dev(), m.ino())))
        })
        .collect();
    let candidates = if job.options.fixed_folder.is_some() {
        let mut data = job.data.lock().unwrap();
        data.known = roots.len();
        data.candidates = roots
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        data.scan_complete = true;
        roots.iter().map(|p| (p.clone(), None)).collect()
    } else {
        scan_candidates(job, roots, service.scan_limit)
    };
    // In-place imports (web uploads) keep their file names: the upload journal tracks
    // them by path.
    let rename_enabled =
        job.options.fixed_folder.is_none() && database.with_conn(|conn| rename::enabled(conn))?;
    let prefix = rename_enabled.then(|| rename::date_prefix(chrono::Local::now()));
    let rename_paths = if rename_enabled {
        database.with_conn(|conn| {
            let base = rename::catalog_base(conn)?;
            Ok(candidates
                .iter()
                .filter_map(|(path, _)| {
                    let path_string = path.to_str()?;
                    (job.placement_required || rename::is_internal(path, base.as_deref()))
                        .then(|| path_string.to_owned())
                })
                .collect::<HashSet<_>>())
        })?
    } else {
        HashSet::new()
    };
    // A job with a fixed folder (web upload) never discards rows, so it needs no lock for this;
    // MAX counts every row as old, and old rows are never deleted.
    let last_old_id = if job.options.fixed_folder.is_none() {
        database.with_conn(|conn| last_import_id(conn))?
    } else {
        i64::MAX
    };
    job.transition(ImportState::Importing);
    let mut batch = Vec::new();
    let mut imported = Vec::new();
    let mut error = None;
    // A folder dropped onto a catalog folder keeps its structure below that folder: the
    // placement rebuilds it from these roots, so the import does not first give the
    // files folder rows at their old place.
    let placed_roots: HashMap<String, PathBuf> = if job.placement_required {
        candidates
            .iter()
            .filter_map(|(path, root)| Some((path.to_string_lossy().into_owned(), root.clone()?)))
            .collect()
    } else {
        HashMap::new()
    };
    for (path, root) in &candidates {
        if job.cancel.load(Ordering::Acquire) || error.is_some() {
            skip(job, path, "notStarted");
            continue;
        }
        if let Err(reason) = check_confinement(path, &job.confine_to) {
            skip(job, path, reason);
            continue;
        }
        if let Some(folder) = &job.options.fixed_folder {
            if path.is_symlink() || path.parent() != Some(folder.root.as_path()) {
                skip(job, path, "invalid");
                continue;
            }
        }
        if job.options.fixed_folder.is_none()
            && path.is_file()
            && crate::archive::is_archive_path(path)
            && root.is_none()
        {
            let grant_id = format!(
                "{}-{}",
                job.id,
                job.data.lock().unwrap().groups.archive.len()
            );
            let grant_id = service
                .archives
                .lock()
                .unwrap()
                .entry((job.id.clone(), path.clone()))
                .or_insert_with(|| ArchiveGrant {
                    parent: job.id.clone(),
                    id: grant_id,
                    expires: None,
                })
                .id
                .clone();
            job.data.lock().unwrap().groups.archive.push(serde_json::json!({"path":path.to_string_lossy(),"state":"pending","grantId":grant_id}));
            continue;
        }
        // Folder runs only hand over models (see `visit`); sliced files get here as files the user
        // named one by one.
        if !files::is_catalog_extension(path) {
            skip(job, path, "unsupported");
            continue;
        }
        if job.source == ImportSource::FolderContents
            && reject_if_sensitive_path(path, sensitive).is_err()
        {
            skip(job, path, "protected");
            continue;
        }
        let path_string = path.to_string_lossy().into_owned();
        if job.options.fixed_folder.is_none() {
            match database.with_conn(|conn| {
                db::find_existing_by_path(conn, &path_string)
                    .map_err(|e| format!("database: {e}").into())
            }) {
                Ok(found) if !found.is_empty() => {
                    job.data
                        .lock()
                        .unwrap()
                        .groups
                        .duplicate
                        .push(DuplicateEntry::new(path_string, "path", &found));
                    continue;
                }
                Err(e) => {
                    skip(job, path, "notStarted");
                    error = Some(e);
                    continue;
                }
                _ => {}
            }
        }
        if job.options.fixed_folder.is_none() && std::fs::metadata(path).is_ok_and(|m| m.len() == 0)
        {
            skip(job, path, "empty");
            continue;
        }
        if job.cancel.load(Ordering::Acquire) {
            skip(job, path, "notStarted");
            continue;
        }
        job.data.lock().unwrap().current = Some(path_string);
        match service.reader.read(path) {
            Ok(mut new_file) => {
                new_file.path = path.to_string_lossy().into_owned();
                batch.push(files::PendingImport {
                    path: path.clone(),
                    folder_root: if job.placement_required {
                        None
                    } else {
                        root.clone()
                    },
                    new_file,
                });
                job.data.lock().unwrap().in_flight = batch.len();
            }
            Err(e) if e.message == "storageFull" => skip(job, path, "storageFull"),
            Err(e) if unreachable_read(&e.message) => skip(job, path, "sourceUnreachable"),
            Err(_) => skip(
                job,
                path,
                if job.options.fixed_folder.is_some() || path.exists() {
                    "invalid"
                } else if matches!(path.try_exists(), Ok(false)) {
                    // Gone since it was picked, e.g. moved into the catalog by an earlier import.
                    "sourceMissing"
                } else {
                    "sourceUnreachable"
                },
            ),
        }
        job.data.lock().unwrap().current = None;
        if batch.len() >= 25 {
            if let Err(e) = flush_models(job, database, &mut batch, &mut imported, &rename_paths) {
                error = Some(e);
            }
        }
    }
    if error.is_none() {
        if let Err(e) = flush_models(job, database, &mut batch, &mut imported, &rename_paths) {
            error = Some(e);
        }
    }
    if error.is_some() {
        let mut data = job.data.lock().unwrap();
        for item in &batch {
            let path = item.path.to_string_lossy().into_owned();
            if !data.groups.imported.iter().any(|f| f.path == path)
                && !data
                    .groups
                    .imported_not_placed
                    .iter()
                    .any(|f| f.path == path)
                && !data.groups.skipped.iter().any(|f| f.path == path)
                && !data.groups.duplicate.iter().any(|f| f.path == path)
            {
                data.groups.skipped.push(SkippedEntry {
                    path,
                    reason: "notStarted".into(),
                });
            }
        }
    }
    let mut missing = HashSet::new();
    if (job.placement_required || !rename_paths.is_empty()) && error.is_none() {
        job.transition(ImportState::Placing);
        for file in &mut imported {
            if !job.placement_required && !rename_paths.contains(&file.path) {
                continue;
            }
            #[cfg(unix)]
            let replaced_root = source_devices.iter().any(|(root, original)| {
                use std::os::unix::fs::MetadataExt;
                confined_relative(Path::new(&file.path), root).is_some()
                    && root.metadata().ok().map(|m| (m.dev(), m.ino())) != *original
            });
            #[cfg(not(unix))]
            let replaced_root = false;
            let mut saved_as = None;
            let reason = if job.cancel.load(Ordering::Acquire) {
                Some("cancelled")
            } else if replaced_root {
                Some("sourceUnreachable")
            } else if let Err(failure) =
                check_confinement_with(Path::new(&file.path), &job.confine_to, |p| {
                    std::fs::symlink_metadata(p)
                })
            {
                // The batch already committed. Undo only a confirmed disappearance,
                // never an unsafe replacement or a failed move of an existing file.
                if failure.missing_under_any_root {
                    if let Err(e) =
                        database.with_conn(|conn| discard_missing_import(conn, file, last_old_id))
                    {
                        error = Some(e);
                        break;
                    }
                    missing.insert(file.id.clone());
                    let mut data = job.data.lock().unwrap();
                    data.groups
                        .imported_not_placed
                        .retain(|e| e.file_id != file.id);
                    data.groups.skipped.push(SkippedEntry {
                        path: file.path.clone(),
                        reason: failure.reason.into(),
                    });
                    continue;
                }
                Some(failure.reason)
            } else {
                let placed = database.with_conn(|conn| {
                    let target = if job.placement_required {
                        let target = job
                            .target_folder_id
                            .as_ref()
                            .and_then(|s| s.parse::<i64>().ok())
                            .ok_or_else(|| CmdError::expected("targetMissing"))?;
                        let folders =
                            db::list_folders(conn).map_err(|e| format!("database: {e}"))?;
                        let folder = folders
                            .iter()
                            .find(|f| f.id == target)
                            .ok_or_else(|| CmdError::expected("targetMissing"))?;
                        if !service.target.exists(Path::new(&folder.path)) {
                            return Err(CmdError::expected("targetMissing"));
                        }
                        reject_if_sensitive_path(Path::new(&folder.path), sensitive)
                            .map_err(|_| CmdError::expected("protected"))?;
                        Some(target)
                    } else {
                        None
                    };
                    let target = match (target, placed_roots.get(&file.path)) {
                        (Some(parent), Some(root)) => Some(placement::ensure_subfolders(
                            conn,
                            parent,
                            Path::new(&file.path),
                            root,
                            sensitive,
                        )?),
                        _ => target,
                    };
                    if prefix.is_none() {
                        placement::move_file_to_folder_with_conn(
                            conn,
                            file.id.parse().unwrap(),
                            target,
                            sensitive,
                        )?;
                    } else if rename_paths.contains(&file.path) {
                        rename::place(
                            conn,
                            file.id.parse().unwrap(),
                            target,
                            prefix.as_deref(),
                            sensitive,
                        )?;
                    }
                    let row = db::get_file(conn, file.id.parse().unwrap())
                        .map_err(|e| format!("database: {e}"))?
                        .ok_or_else(|| CmdError::from("file missing"))?;
                    // The date prefix alone was asked for; a number was not.
                    let expected = rename::import_name(&file.name, prefix.as_deref(), 1);
                    saved_as = (row.name != file.name && row.name != expected)
                        .then(|| row.name.clone());
                    file.name = row.name;
                    file.path = row.path;
                    file.folder_id = row.folder_id.map(|id| id.to_string()).unwrap_or_default();
                    Ok(())
                });
                match placed {
                    Ok(()) => None,
                    Err(e) if e.message.starts_with("database:") => {
                        error = Some(e);
                        break;
                    }
                    Err(error) => {
                        // These errors are represented by a result reason rather than
                        // returned to the host. Preserve detailed desktop recovery
                        // diagnostics through an optional, silent-by-default adapter.
                        job.events.diagnostic(&error);
                        Some(match error.message.as_str() {
                            "storageOffline" => "storageOffline",
                            "storageFull" => "storageFull",
                            "targetMissing" => "targetMissing",
                            "protected" => "protected",
                            _ => "moveFailed",
                        })
                    }
                }
            };
            let mut data = job.data.lock().unwrap();
            if let Some(reason) = reason {
                if let Some(entry) = data
                    .groups
                    .imported_not_placed
                    .iter_mut()
                    .find(|e| e.file_id == file.id)
                {
                    entry.reason = reason.into();
                }
            } else {
                let original = data
                    .groups
                    .imported_not_placed
                    .iter()
                    .find(|e| e.file_id == file.id)
                    .map(|e| e.path.clone())
                    .unwrap_or_else(|| file.path.clone());
                data.groups
                    .imported_not_placed
                    .retain(|e| e.file_id != file.id);
                data.groups.imported.push(ImportedEntry {
                    path: original,
                    file_id: file.id.clone(),
                    folder_id: (!file.folder_id.is_empty()).then(|| file.folder_id.clone()),
                    saved_as,
                });
            }
        }
    }
    if error.is_none() && job.options.fixed_folder.is_none() && job.confine_to.is_empty() {
        // An open handle survives unlink. Check the final paths once, after the last
        // batch and any moves, so an in-place import cannot leave a dangling row.
        for file in &imported {
            let path = Path::new(&file.path);
            if matches!(path.try_exists(), Ok(false)) {
                database.with_conn(|conn| discard_missing_import(conn, file, last_old_id))?;
                missing.insert(file.id.clone());
                skip(job, path, "sourceMissing");
            }
        }
    }
    imported.retain(|file| !missing.contains(&file.id));
    let mut data = job.data.lock().unwrap();
    if !missing.is_empty() {
        data.groups
            .imported
            .retain(|e| !missing.contains(&e.file_id));
        data.groups
            .imported_not_placed
            .retain(|e| !missing.contains(&e.file_id));
        for duplicate in &mut data.groups.duplicate {
            if duplicate
                .existing_file_id
                .as_ref()
                .is_some_and(|id| missing.contains(id))
            {
                duplicate.existing_file_id = None;
                duplicate.existing_file_name = None;
            }
        }
    }
    *job.legacy.lock().unwrap() = Some(ImportResultDto {
        duplicate_entries: data.groups.duplicate.clone(),
        imported,
        duplicate_count: data.groups.duplicate.len() as i64,
        pending_archives: data
            .groups
            .archive
            .iter()
            .filter_map(|a| a["path"].as_str().map(String::from))
            .collect(),
        skipped: data
            .groups
            .skipped
            .iter()
            .map(|s| files::SkippedFileDto {
                path: s.path.clone(),
                reason: match s.reason.as_str() {
                    "emptyFolder" => files::SkipReason::EmptyFolder,
                    "sourceUnreachable" => files::SkipReason::SourceUnreachable,
                    "empty" => files::SkipReason::Empty,
                    "invalid" => files::SkipReason::Invalid,
                    _ => files::SkipReason::Failed,
                },
            })
            .collect(),
    });
    if let Some(e) = error {
        Err(e)
    } else {
        Ok(())
    }
}

pub fn heartbeat<A: ArchiveTypes>(job: Arc<ImportJob<A>>) {
    heartbeat_with_wait(job, || std::thread::sleep(Duration::from_millis(250)));
}

fn heartbeat_with_wait<A: ArchiveTypes>(job: Arc<ImportJob<A>>, mut wait: impl FnMut()) {
    while !job.progress().state.terminal() {
        wait();
        if job.progress().state.terminal() {
            break;
        }
        job.event();
    }
}
#[cfg(test)]
mod scan_tests {
    use super::*;
    use std::sync::mpsc;

    #[cfg(windows)]
    #[test]
    fn confinement_accepts_only_normal_descendants_of_unc_shares() {
        for root in [r"\\?\UNC\server\share", r"\\server\share"] {
            let root = Path::new(root);
            let child = crate::join_unresolved(root, "sub/a.stl");
            assert_eq!(
                confined_relative(&child, root),
                Some(Path::new(r"sub\a.stl"))
            );
            for tail in ["../outside", "sub/../outside", "C:/outside"] {
                assert!(confined_relative(&crate::join_unresolved(root, tail), root).is_none());
            }
            assert!(confined_relative(Path::new(r"\\other\share\a.stl"), root).is_none());
        }
    }

    #[derive(Default)]
    struct Clock(AtomicU64);
    impl ImportClock for Clock {
        fn now_ms(&self) -> u64 {
            self.0.load(Ordering::Relaxed)
        }
    }
    #[derive(Default)]
    struct Events(Mutex<Vec<serde_json::Value>>);
    impl ImportEvents for Events {
        fn emit(&self, name: &str, payload: serde_json::Value) {
            if name == "import://progress" {
                self.0.lock().unwrap().push(payload);
            }
        }
    }

    #[test]
    fn setup_reports_a_root_lost_between_stat_and_read_dir() {
        let dir = std::env::temp_dir().join(format!("lost-setup-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let service = ImportJobs::default();
        let job = service
            .enqueue(ImportSource::SetupAdopt, None, false, None)
            .unwrap();
        let out = scan_candidates_observed(&job, std::slice::from_ref(&dir), 10, || {
            std::fs::remove_dir(&dir).unwrap();
        });
        assert!(out.is_empty());
        let data = job.data.lock().unwrap();
        assert_eq!(data.known, 1);
        assert_eq!(data.groups.skipped[0].reason, "sourceUnreachable");
    }

    #[test]
    fn scanning_heartbeat_reports_growing_found_with_injected_clock_and_limit() {
        for limit in [2, usize::MAX] {
            let dir =
                std::env::temp_dir().join(format!("scan_found_{}_{}", std::process::id(), limit));
            std::fs::create_dir_all(&dir).unwrap();
            for i in 0..3 {
                std::fs::write(dir.join(format!("{i}.stl")), b"stl").unwrap();
            }
            std::fs::write(dir.join("ignored.txt"), b"text").unwrap();
            let clock = Arc::new(Clock::default());
            let events = Arc::new(Events::default());
            let service = ImportJobs {
                clock: clock.clone(),
                events: events.clone(),
                scan_limit: limit,
                ..ImportJobs::default()
            };
            let job = service
                .enqueue(ImportSource::Folder, None, false, None)
                .unwrap();
            service.next().unwrap();
            let (visited_tx, visited_rx) = mpsc::channel();
            let (resume_tx, resume_rx) = mpsc::channel();
            std::thread::scope(|scope| {
                let scan_job = job.clone();
                let scan_dir = dir.clone();
                let scan_limit = service.scan_limit;
                scope.spawn(move || {
                    let candidates =
                        scan_candidates_observed(&scan_job, &[scan_dir], scan_limit, || {
                            visited_tx.send(()).unwrap();
                            resume_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                        });
                    assert_eq!(candidates.len(), limit.min(3));
                    scan_job.finish(None);
                    drop(visited_tx);
                });
                let mut paused = false;
                heartbeat_with_wait(job.clone(), || {
                    if paused {
                        resume_tx.send(()).unwrap();
                    }
                    paused = visited_rx.recv_timeout(Duration::from_secs(5)).is_ok();
                    clock.0.fetch_add(250, Ordering::Relaxed);
                });
            });
            let recorded = events.0.lock().unwrap();
            let scanning: Vec<_> = recorded
                .iter()
                .filter(|p| p["state"] == "scanning" && p["elapsedMs"] != 0)
                .collect();
            let found: Vec<_> = scanning
                .iter()
                .map(|p| p["found"].as_u64().unwrap())
                .collect();
            assert_eq!(found, (0..=limit.min(3) as u64).collect::<Vec<_>>());
            for (i, payload) in scanning.iter().enumerate() {
                assert!(payload["total"].is_null());
                assert_eq!(payload["done"], 0);
                assert_eq!(payload["current"], dir.to_string_lossy().as_ref());
                assert_eq!(payload["elapsedMs"], (i as u64 + 1) * 250);
            }
            assert_eq!(job.progress().found, limit.min(3));
            assert_eq!(job.progress().scan_complete, limit == usize::MAX);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[cfg(test)]
mod folder_contents_tests {
    use super::*;

    #[test]
    fn archive_count_stops_at_scan_limit_and_cancellation() {
        let dir = std::env::temp_dir().join(format!("archive_scan_limit_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("before")).unwrap();
        std::fs::create_dir_all(dir.join("after")).unwrap();
        std::fs::write(dir.join("before/a.zip"), b"archive").unwrap();
        std::fs::write(dir.join("model.stl"), b"model").unwrap();
        std::fs::write(dir.join("after/b.7z"), b"archive").unwrap();
        let roots = [dir.join("before"), dir.join("model.stl"), dir.join("after")];
        let service = ImportJobs::default();
        let job = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        assert_eq!(scan_candidates(&job, &roots, 1).len(), 1);
        assert_eq!(job.progress().archives_skipped, 1);
        assert!(!job.progress().scan_complete);
        assert!(job.cancel.load(Ordering::Acquire));
        let cancelled = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        cancelled.cancel.store(true, Ordering::Release);
        assert!(scan_candidates(&cancelled, &roots, usize::MAX).is_empty());
        assert_eq!(cancelled.progress().archives_skipped, 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_runs_leave_sliced_files_alone_but_files_named_one_by_one_pass() {
        let dir = std::env::temp_dir().join(format!("folder_sliced_scan_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["model.stl", "print.gcode", "print.BGCODE", "layer.ctb"] {
            std::fs::write(dir.join(name), b"test").unwrap();
        }
        let service = ImportJobs::default();
        for source in [ImportSource::Folder, ImportSource::FolderContents] {
            let job = service.enqueue(source, None, false, None).unwrap();
            let found = scan_candidates(&job, std::slice::from_ref(&dir), usize::MAX);
            let names: Vec<_> = found
                .iter()
                .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            assert_eq!(
                names,
                vec!["model.stl"],
                "{source:?}: a folder run takes models only"
            );
        }
        let job = service
            .enqueue(ImportSource::Files, None, false, None)
            .unwrap();
        let named = [dir.join("print.gcode"), dir.join("print.BGCODE")];
        assert_eq!(
            scan_candidates(&job, &named, usize::MAX).len(),
            2,
            "single files are always handed on"
        );
        assert!(files::is_catalog_extension(&named[0]) && files::is_catalog_extension(&named[1]));
        let resin = [dir.join("layer.ctb")];
        assert!(
            files::is_catalog_extension(&resin[0]),
            "a resin file is catalogued like G-code"
        );
        assert_eq!(
            scan_candidates(&job, &resin, usize::MAX).len(),
            1,
            "a single resin file is handed on"
        );
        assert!(
            !files::is_catalog_extension(&dir.join("layer.lys")),
            "project files of resin slicers are not print output"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_contents_scan_filters_files_without_mirrored_roots() {
        let dir = std::env::temp_dir().join(format!("folder_contents_scan_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        for name in [
            "model.3mf",
            "nested/model.STL",
            "model.stp",
            "model.step",
            "model.obj",
            ".hidden/model.stl",
            ".hidden.stl",
            "~$temp.stl",
            "archive.zip",
            "partial.stl.part",
            "readme.txt",
        ] {
            std::fs::write(dir.join(name), b"test").unwrap();
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("nested"), dir.join("linked")).unwrap();
            std::os::unix::fs::symlink(dir.join("model.obj"), dir.join("linked.obj")).unwrap();
        }
        let service = ImportJobs::default();
        let job = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        let candidates = scan_candidates(&job, std::slice::from_ref(&dir), usize::MAX);
        assert_eq!(candidates.len(), 5);
        assert!(candidates.iter().all(|(_, root)| root.is_none()));
        assert!(job.data.lock().unwrap().scan_complete);
        let limited = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        assert_eq!(
            scan_candidates(&limited, std::slice::from_ref(&dir), 2).len(),
            2
        );
        assert!(!limited.data.lock().unwrap().scan_complete);
        assert!(limited.cancel.load(Ordering::Acquire));
        let cancelled = service
            .enqueue(ImportSource::FolderContents, None, false, None)
            .unwrap();
        cancelled.cancel.store(true, Ordering::Release);
        assert!(scan_candidates(&cancelled, std::slice::from_ref(&dir), usize::MAX).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod trash_scan_tests {
    use super::*;
    #[test]
    fn job_scan_excludes_web_trash_for_every_source_kind() {
        let root = crate::unique_test_dir("trash_job_scan");
        for name in [".katalog-papierkorb", ".other", "normal"] {
            std::fs::create_dir(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("model.stl"), b"x").unwrap();
        }
        for source in [
            ImportSource::Files,
            ImportSource::Folder,
            ImportSource::FolderContents,
            ImportSource::Dropped,
            ImportSource::SetupAdopt,
            ImportSource::Archive,
        ] {
            let service = ImportJobs::default();
            let job = service.enqueue(source, None, false, None).unwrap();
            let out = scan_candidates(&job, std::slice::from_ref(&root), 100);
            assert!(
                !out.iter()
                    .any(|(p, _)| p.starts_with(root.join(".katalog-papierkorb"))),
                "{source:?}"
            );
            assert_eq!(
                out.len(),
                if source == ImportSource::FolderContents {
                    1
                } else {
                    2
                }
            );
            assert!(scan_candidates(&job, &[root.join(".katalog-papierkorb")], 100).is_empty());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn confinement_distinguishes_io_failures_from_unsafe_paths() {
        let root = std::env::temp_dir().join(format!("confinement-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let roots = std::slice::from_ref(&root);
        let path = root.join("file.stl");
        assert_eq!(check_confinement(&path, roots), Err("sourceMissing"));
        std::fs::write(&path, b"model").unwrap();
        assert_eq!(check_confinement(&path, roots), Ok(()));
        assert_eq!(
            check_confinement(&root.with_extension("other"), roots),
            Err("unsafe")
        );
        for code in [
            libc::EHOSTDOWN,
            libc::ENOTCONN,
            libc::EIO,
            libc::ESTALE,
            libc::ETIMEDOUT,
            libc::EACCES,
        ] {
            let error = || std::io::Error::from_raw_os_error(code);
            assert_eq!(
                check_confinement_with(&path, roots, |_| Err(error())).map_err(|e| e.reason),
                Err("sourceUnreachable")
            );
            assert!(unreachable_read(&error().to_string()));
        }
        assert!(!unreachable_read("invalid model"));
        let link = root.join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert_eq!(
            check_confinement(&link.join("file.stl"), roots),
            Err("unsafe")
        );
        let missing = link.join("missing");
        assert_eq!(
            check_confinement_with(&missing, &[root.clone(), link.clone()], |p| {
                std::fs::symlink_metadata(p)
            }),
            Err(ConfinementFailure {
                reason: "unsafe",
                missing_under_any_root: true
            })
        );
        assert_eq!(
            check_confinement(&missing, &[link, root.clone()]),
            Err("sourceMissing")
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
