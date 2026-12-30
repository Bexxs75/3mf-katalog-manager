//! Source copies share the upload job controls and catalog writer lifetime.
use super::*;
use crate::source_dirs::SourceAdapter;
use katalog_core::{
    error_code::ErrorCode,
    import::{discard_missing_import, last_import_id, sources, ImportError},
    upload_fs::Directory,
};
use std::collections::HashSet;
use std::io::{self, Read, Write};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StartSource {
    root_idx: usize,
    #[serde(default)]
    rel: String,
    target_folder_id: Option<String>,
}

pub(super) async fn start(app: Arc<App>, session: Session, args: Value) -> Response {
    let Ok(args) = serde_json::from_value::<StartSource>(args) else {
        return crate::web::error_coded(422, ErrorCode::ReqInvalidArguments, &[]);
    };
    let guard = match app.geometry.barrier.writer() {
        Ok(g) => g,
        Err(_) => return crate::barrier::maintenance(),
    };
    let _change = app.changes.lock().await;
    if !authenticated(&app, &session) {
        return error(401, "session_expired");
    }
    // A forbidden root index or relative path is rejected up front instead of
    // failing later inside the job; link and file checks stay in the job.
    let adapter = SourceAdapter {
        roots: &app.config.source_roots,
    };
    if adapter.requested(args.root_idx, &args.rel).is_err() {
        return crate::web::error_coded(400, ErrorCode::SourceRootNotAllowed, &[]);
    }
    let rt = app.uploads.as_ref().unwrap().clone();
    if let Err(e) = rt.store.ensure_importable() {
        return fail(e);
    }
    let permit = match rt.active.clone().try_acquire_owned() {
        Ok(p) => p,
        Err(_) => return crate::write::retry(503),
    };
    let store = rt.store.clone();
    let upload_guard = match tokio::task::spawn_blocking(move || store.begin_source_import()).await
    {
        Ok(Ok(guard)) => guard,
        Ok(Err(e)) => return fail(e),
        Err(_) => return error(500, "import_internal"),
    };
    let id = match random_id() {
        Ok(id) => id,
        Err(r) => return r,
    };
    let job = Arc::new(Job {
        view: Mutex::new(JobView {
            job_id: id.clone(),
            state: "queued".into(),
            current: None,
            total: 0,
            skipped: 0,
            done: 0,
            files: Vec::new(),
            kind: None,
            source: true,
            empty: false,
        }),
        cancel: AtomicBool::new(false),
    });
    rt.jobs.lock().unwrap().insert(id.clone(), job.clone());
    rt.publish(&job, false);
    let response_id = id.clone();
    let worker = app.clone();
    tokio::task::spawn_blocking(move || {
        let (_guard, _permit, _upload_guard) = (guard, permit, upload_guard);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(&worker, &rt, &job, args)
        }));
        // Keep polling on the running view until the complete result (including
        // source-specific params) is available from the journal.
        let mut view = job.view.lock().unwrap().clone();
        let mut params = Vec::new();
        view.current = None;
        view.state = if job.cancel.load(Ordering::Acquire) {
            "cancelled"
        } else if matches!(result, Ok(Ok(()))) {
            "completed"
        } else {
            "failed"
        }
        .into();
        view.kind = match result {
            // A cancelled run ends in an error inside `run`; the user asked for it, so it is no failure.
            _ if view.state == "cancelled" => Some("cancelled".into()),
            Ok(Err(e)) if ErrorCode::ALL.iter().any(|code| code.as_str() == e.message) => {
                params = e.params;
                Some(e.message)
            }
            Ok(Err(_)) | Err(_) => Some("import_failed".into()),
            _ => None,
        };
        let mut value = serde_json::to_value(view).unwrap();
        if !params.is_empty() {
            value["params"] = json!(params);
        }
        if rt.store.save_job(&id, value.clone()).is_ok() {
            rt.jobs.lock().unwrap().remove(&id);
            rt.hub.lock().unwrap().publish("import-finished", value);
        } else {
            rt.store.require_restart();
            let mut view = job.view.lock().unwrap();
            view.current = None;
            view.state = "failed".into();
            view.kind = Some("restart_required".into());
            drop(view);
            rt.publish(&job, true);
        }
    });
    Json(json!({"jobId":response_id})).into_response()
}

#[derive(Clone, Copy)]
enum Side {
    Source,
    Target,
}

fn classify(e: &io::Error, side: Side) -> ErrorCode {
    use katalog_core::file_error::FileError;
    match FileError::classify(e) {
        FileError::Full => ErrorCode::SourceImportSpace,
        FileError::Offline if matches!(side, Side::Target) => ErrorCode::StorageOffline,
        _ if matches!(side, Side::Target) => ErrorCode::SourceImportWriteFailed,
        _ => crate::source_dirs::source_error_code(e),
    }
}

fn source_error(e: io::Error) -> ImportError {
    ImportError::coded(classify(&e, Side::Source))
}

fn target_error(e: io::Error) -> ImportError {
    ImportError::coded(classify(&e, Side::Target))
}

fn numbered_name(stem: &str, ext: &str, n: usize) -> String {
    let suffix = format!(" ({n}).{ext}");
    let mut cut = stem.len().min(255usize.saturating_sub(suffix.len()));
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}{suffix}", &stem[..cut])
}

fn stopped(app: &App, job: &Job) -> bool {
    if app.geometry.barrier.snapshot().state != crate::barrier::State::Open {
        job.cancel.store(true, Ordering::Release);
    }
    job.cancel.load(Ordering::Acquire)
}

/// Names in `target` that catalog rows hold although the disk may not show them, such as models in
/// the trash. As for uploads, a model only removed from the catalog does not hold its name: adding
/// the same file again brings that model back.
fn reserved_names(app: &App, target: &Path) -> ImportResult<HashSet<String>> {
    let database = |_| ImportError::from("database");
    let conn = db::open_read_only(&app.config.db_path).map_err(|_| ImportError::from("database"))?;
    let mut rows = conn
        .prepare("SELECT path FROM files WHERE NOT (deleted_at IS NOT NULL AND trash_path IS NULL)")
        .map_err(database)?;
    let paths = rows
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(database)?;
    Ok(paths
        .iter()
        .map(Path::new)
        .filter(|path| path.parent() == Some(target))
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .collect())
}

/// A destination is owned until its database insert has succeeded.
struct CopyFile<'a> {
    dir: &'a Directory,
    name: String,
    keep: bool,
}
impl Drop for CopyFile<'_> {
    fn drop(&mut self) {
        if !self.keep {
            let _ = self.dir.unlink(&self.name);
        }
    }
}

fn copy_file<'a>(
    dir: &'a Directory,
    name: &str,
    reserved: &HashSet<String>,
    mut source: std::fs::File,
    size: u64,
    cancelled: impl Fn() -> bool,
) -> ImportResult<CopyFile<'a>> {
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or("model");
    let ext = path.extension().and_then(|n| n.to_str()).unwrap_or("");
    let mut attempt = 0;
    let (name, mut target) = loop {
        let candidate = if attempt == 0 {
            name.to_owned()
        } else {
            numbered_name(stem, ext, attempt)
        };
        let created = if reserved.contains(&candidate) {
            Err(io::ErrorKind::AlreadyExists.into())
        } else {
            dir.create(&candidate)
        };
        match created {
            Ok(file) => break (candidate, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 999 => attempt += 1,
            Err(e) => return Err(target_error(e)),
        }
        if cancelled() {
            return Err("cancelled".into());
        }
    };
    let owned = CopyFile {
        dir,
        name,
        keep: false,
    };
    let mut remaining = size;
    let mut buffer = [0; 65536];
    while remaining > 0 {
        if cancelled() {
            return Err("cancelled".into());
        }
        let length = buffer.len().min(remaining as usize);
        let n = source.read(&mut buffer[..length]).map_err(source_error)?;
        if n == 0 {
            return Err(ImportError::coded(ErrorCode::SourceFolderMoved));
        }
        target.write_all(&buffer[..n]).map_err(target_error)?;
        remaining -= n as u64;
    }
    if cancelled() {
        return Err("cancelled".into());
    }
    if source.read(&mut buffer[..1]).map_err(source_error)? != 0 {
        return Err(ImportError::coded(ErrorCode::SourceFolderMoved));
    }
    target.sync_all().map_err(target_error)?;
    dir.sync().map_err(target_error)?;
    Ok(owned)
}

/// The destination must lie in a catalog root and not in the trash or the upload folder. The
/// folder path comes from the database (which a restored backup can fill with anything), so it
/// is compared after resolving links, not as written.
fn target_allowed(app: &App, target: &Path) -> bool {
    let Ok(target) = std::fs::canonicalize(target) else {
        return false;
    };
    let canonical = |p: &Path| std::fs::canonicalize(p).ok();
    if !app
        .config
        .roots
        .iter()
        .filter_map(|r| canonical(r))
        .any(|r| target.starts_with(r))
    {
        return false;
    }
    let mut blocked: Vec<PathBuf> = app
        .config
        .roots
        .iter()
        .filter_map(|r| canonical(r))
        .map(|r| r.join(katalog_core::fsops::TRASH))
        .collect();
    blocked.extend(app.config.upload.iter().filter_map(|u| canonical(&u.dir)));
    blocked.extend(
        app.config
            .db_path
            .parent()
            .and_then(|d| canonical(&d.join("trash"))),
    );
    !blocked.iter().any(|b| target.starts_with(b))
}

fn run(app: &App, rt: &Runtime, job: &Job, args: StartSource) -> ImportResult<()> {
    let fs = SourceAdapter {
        roots: &app.config.source_roots,
    };
    let source_root = fs.requested(args.root_idx, &args.rel)?;
    let label = || {
        let mut label = app.config.source_roots[args.root_idx]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !args.rel.is_empty() {
            label.push('/');
            label.push_str(&args.rel);
        }
        label
    };
    let walked = fs.import_selection(args.root_idx, &args.rel).map_err(|mut error| {
        if error.message == ErrorCode::SourceFolderDisconnected.as_str() {
            error.params = vec![label()];
        }
        error
    })?;
    let in_place = app.config.roots.iter().any(|r| source_root.starts_with(r));
    let target = if in_place {
        source_root.clone()
    } else if let Some(id) = args.target_folder_id {
        let id: i64 = id
            .parse()
            .map_err(|_| ImportError::coded(ErrorCode::ReqInvalidArguments))?;
        let mut database = Database {
            app,
            cancel: &job.cancel,
            folder: FixedFolder {
                id: 0,
                root: source_root.clone(),
            },
        };
        database.with_conn(|conn| {
            db::list_folders(conn)?
                .into_iter()
                .find(|f| f.id == id)
                .map(|f| PathBuf::from(f.path))
                .ok_or_else(|| ImportError::coded(ErrorCode::SourceNoCatalogFolder))
        })?
    } else {
        app.config
            .roots
            .first()
            .cloned()
            .ok_or_else(|| ImportError::coded(ErrorCode::SourceNoCatalogFolder))?
    };
    if !target_allowed(app, &target) {
        return Err(ImportError::coded(ErrorCode::SourceRootNotAllowed));
    }
    if !in_place {
        crate::web::fileops::check_destination(
            &app.config,
            &target,
            crate::web::fileops::TRANSFER_PROBE,
        )?;
    }
    import_files(app, rt, job, &source_root, &target, walked, in_place).map_err(|mut error| {
        // Only expose the same root label and relative path as the source picker.
        let basename = |path: &Path| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        if error.message == ErrorCode::SourceImportWriteFailed.as_str() {
            error.params = vec![basename(&target)];
        } else if [
            ErrorCode::SourceFolderUnreadable,
            ErrorCode::SourceFolderDisconnected,
            ErrorCode::SourceFolderMoved,
        ]
        .iter()
        .any(|code| error.message == code.as_str())
        {
            error.params = vec![label()];
            if let Some(name) = &job.view.lock().unwrap().current {
                error.params.push(name.clone());
            }
        }
        error
    })
}

fn import_files(
    app: &App,
    rt: &Runtime,
    job: &Job,
    source_root: &Path,
    target: &Path,
    walked: sources::Walked,
    in_place: bool,
) -> ImportResult<()> {
    let fs = SourceAdapter {
        roots: &app.config.source_roots,
    };
    let destination = Directory::open(target).map_err(target_error)?;
    let reserved = if in_place {
        HashSet::new()
    } else {
        reserved_names(app, target)?
    };
    if !in_place {
        sources::check_copy_space(
            walked.files.iter().map(|(_, size)| *size),
            destination.available().map_err(target_error)?,
        )?;
    }
    {
        let mut view = job.view.lock().unwrap();
        view.state = "importing".into();
        view.total = walked.files.len();
        view.skipped = walked.skipped;
        view.empty = walked.empty;
    }
    let finish = |record| {
        {
            let mut view = job.view.lock().unwrap();
            view.done += 1;
            view.files.push(record);
        }
        rt.publish(job, false);
    };
    let changed = |mut record: FileResult| -> ImportResult<()> {
        // A missing selection or a replaced root is still a job failure.
        fs.directory(source_root).map_err(source_error)?;
        record.kind = Some("source_changed".into());
        finish(record);
        Ok(())
    };
    for (index, (source_path, size)) in walked.files.into_iter().enumerate() {
        if stopped(app, job) {
            break;
        }
        let name = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| ImportError::coded(ErrorCode::SourcePathInvalid))?;
        job.view.lock().unwrap().current = Some(name.into());
        rt.publish(job, false);
        let mut record = FileResult {
            upload_id: format!("source-{index}"),
            name: name.into(),
            state: "invalid".into(),
            file_id: None,
            existing_file_id: None,
            existing_file_name: None,
            kind: None,
            models: None,
            skipped: None,
        };
        let source = match fs
            .open_file(&source_path)
            .and_then(|file| Ok((file.metadata()?.len(), file)))
        {
            Ok((len, file)) if len == size => file,
            Err(e)
                if matches!(
                    classify(&e, Side::Source),
                    ErrorCode::SourceFolderDisconnected | ErrorCode::SourceImportSpace
                ) && fs.directory(source_root).is_err() =>
            {
                return Err(source_error(e))
            }
            // Present but unreadable: the generic "could not be read", not "removed or changed".
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                fs.directory(source_root).map_err(source_error)?;
                finish(record);
                continue;
            }
            _ => {
                changed(record)?;
                continue;
            }
        };
        let mut copied = if in_place {
            None
        } else {
            match copy_file(
                &destination,
                name,
                &reserved,
                source.try_clone().map_err(source_error)?,
                size,
                || stopped(app, job),
            ) {
                Ok(copy) => Some(copy),
                Err(e) if e.message == ErrorCode::SourceFolderMoved.as_str() => {
                    changed(record)?;
                    continue;
                }
                // Network shares answer a read of a deleted file with an error, not with its old content.
                Err(e)
                    if (e.message == ErrorCode::SourceFolderUnreadable.as_str()
                        || e.message == ErrorCode::SourceFolderDisconnected.as_str())
                        && fs
                            .open_file(&source_path)
                            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
                {
                    changed(record)?;
                    continue;
                }
                Err(e) => return Err(e),
            }
        };
        let path = copied
            .as_ref()
            .map_or_else(|| source_path.clone(), |c| target.join(&c.name));
        let input = match &copied {
            Some(c) => destination.read(&c.name).map_err(target_error)?,
            None => source,
        };
        let parsed = files::read_web_model(
            input,
            &path,
            copied.as_ref().map_or(name, |copy| &copy.name),
            app.config.upload.as_ref().unwrap().limits,
        );
        if in_place && matches!(&parsed, Err(reason) if reason == "changed") {
            changed(record)?;
            continue;
        }
        if let Ok(new_file) = parsed {
            let parent = path.parent().unwrap();
            let mut database = Database {
                app,
                cancel: &job.cancel,
                folder: FixedFolder {
                    id: 0,
                    root: parent.to_owned(),
                },
            };
            let (folder, last_old_id) = database.with_conn(|c| {
                let folder = db::ensure_folder_path(c, target, parent)?;
                Ok((folder, last_import_id(c)?))
            })?;
            database.folder.id = folder;
            let mut batch = vec![PendingImport {
                path,
                folder_root: None,
                new_file,
            }];
            let mut result = files::empty_import_result();
            let mut duplicates = Vec::new();
            files::store_batch_detailed(
                &mut database,
                &mut batch,
                &mut result,
                files::ImportMode::Batched,
                &mut duplicates,
            )?;
            if let Some(imported) = result.imported.first() {
                if let Some(copy) = copied.as_mut() {
                    copy.keep = true;
                } else if fs
                    .open_file(&source_path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    // An open handle survives unlink. Once committed, cleanup must
                    // run even if cancellation arrived during the transaction.
                    {
                        let mut conn = app
                            .writer
                            .as_ref()
                            .unwrap()
                            .conn
                            .lock()
                            .map_err(|_| ImportError::from("database"))?;
                        discard_missing_import(&mut conn, imported, last_old_id)?;
                    }
                    changed(record)?;
                    continue;
                }
                record.state = "imported".into();
                record.file_id = Some(imported.id.clone());
            } else if let Some(duplicate) = duplicates.first() {
                record.state = "duplicate".into();
                record.existing_file_id = duplicate.existing_file_id.clone();
                record.existing_file_name = duplicate.existing_file_name.clone();
                record.kind = Some(duplicate.kind.clone());
            }
        }
        finish(record);
    }
    // An unmounted share leaves an empty mount point behind: that is a failed job, not a finished one.
    let lost = job
        .view
        .lock()
        .unwrap()
        .files
        .iter()
        .any(|f| f.kind.as_deref() == Some("source_changed"));
    if lost
        && !stopped(app, job)
        && std::fs::read_dir(source_root)
            .map_err(source_error)?
            .next()
            .is_none()
    {
        return Err(ImportError::coded(ErrorCode::SourceFolderMoved));
    }
    Ok(())
}

#[cfg(test)]
#[path = "source_import/tests.rs"]
mod tests;

#[test]
fn numbered_name_preserves_utf8_and_extension() {
    let stem = format!("{}äxyz", "x".repeat(246));
    for n in [1, 10, 999] {
        let name = numbered_name(&stem, "obj", n);
        assert!(name.len() <= 255);
        assert!(stem.starts_with(name.strip_suffix(&format!(" ({n}).obj")).unwrap()));
    }
}

#[test]
fn source_import_classifies_io_by_side() {
    for errno in [
        libc::ENOTCONN,
        libc::EHOSTDOWN,
        libc::EHOSTUNREACH,
        libc::ETIMEDOUT,
        libc::EIO,
        libc::ESTALE,
    ] {
        let e = io::Error::from_raw_os_error(errno);
        assert_eq!(
            classify(&e, Side::Source),
            ErrorCode::SourceFolderDisconnected
        );
        assert_eq!(classify(&e, Side::Target), ErrorCode::StorageOffline);
    }
    for errno in [libc::ENOSPC, libc::EDQUOT] {
        for side in [Side::Source, Side::Target] {
            assert_eq!(
                classify(&io::Error::from_raw_os_error(errno), side),
                ErrorCode::SourceImportSpace
            );
        }
    }
    let missing = io::ErrorKind::NotFound.into();
    assert_eq!(
        classify(&missing, Side::Source),
        ErrorCode::SourceFolderMoved
    );
    assert_eq!(
        classify(&missing, Side::Target),
        ErrorCode::SourceImportWriteFailed
    );
    assert_eq!(
        classify(&io::ErrorKind::PermissionDenied.into(), Side::Source),
        ErrorCode::SourceFolderUnreadable
    );
}
