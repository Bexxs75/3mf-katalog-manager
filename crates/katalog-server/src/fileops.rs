//! File operations hold import admission and this runtime mutex inside one
//! non-cancellable blocking worker. DB callbacks and ledger locks never overlap.
use super::*;
use crate::fileops_safety::DestructiveKind;
use crate::fileops_startup::{DbAdapter, ServerLedger};
use katalog_core::fsops::{self, FileOps, FolderTrashSnapshot, FsDatabase, TrashSnapshot};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
#[path = "disk_start_sync.rs"]
pub(crate) mod disk_start_sync;
#[path = "fileops_disksync.rs"]
pub(crate) mod disksync;
type Ops = FileOps<DbAdapter, ServerLedger>;
pub(super) struct Runtime {
    pub(super) state: Mutex<RuntimeState>,
    blocked: AtomicBool,
    op_ids: Mutex<Vec<String>>,
    /// One companion upload at a time, so at most one temporary file of up to the maximum size is being written.
    pub(super) companion_slot: Arc<tokio::sync::Semaphore>,
}
pub(super) struct RuntimeState {
    ops: Ops,
    snapshots: HashMap<String, Snapshot>,
    folder_snapshots: HashMap<String, FolderSnapshot>,
    /// Disk-comparison plans (W2), in memory only.
    plans: HashMap<String, disksync::Plan>,
}
struct Snapshot {
    session: String,
    created: u64,
    snapshot: TrashSnapshot,
    cutoff: Option<chrono::DateTime<chrono::FixedOffset>>,
}
struct FolderSnapshot {
    session: String,
    created: u64,
    snapshot: FolderTrashSnapshot,
}
impl Runtime {
    pub(super) fn new(ops: Ops) -> Self {
        Self {
            companion_slot: Arc::new(tokio::sync::Semaphore::new(1)),
            blocked: AtomicBool::new(ops.journal.is_blocked()),
            op_ids: Mutex::new(ops.journal.pending_op_ids()),
            state: Mutex::new(RuntimeState {
                ops,
                snapshots: HashMap::new(),
                folder_snapshots: HashMap::new(),
                plans: HashMap::new(),
            }),
        }
    }
    pub(super) fn recover_for_restore(&self) -> Result<(), ()> {
        let mut state = self.state.lock().map_err(|_| ())?;
        let report = state.ops.recover().map_err(|_| ())?;
        if !report.manual.is_empty() {
            return Err(());
        }
        state.ops.finish_recovery().map_err(|_| ())?;
        if !state.ops.journal.is_empty() {
            return Err(());
        }
        Ok(())
    }
    fn blocked_response(&self) -> Response {
        (StatusCode::SERVICE_UNAVAILABLE,Json(json!({"kind":"restart_required","message":"restart_required","expected":false,"opIds":*self.op_ids.lock().unwrap()}))).into_response()
    }
    #[cfg(test)]
    pub(super) fn block_for_test(&self) {
        self.blocked.store(true, Ordering::Release);
    }
    #[cfg(test)]
    pub(super) fn pending_entries_for_test(&self) -> usize {
        self.state
            .lock()
            .unwrap()
            .ops
            .journal
            .pending_op_ids()
            .len()
    }
    /// Blocks the journal the way a failed operation does, without touching any entry.
    #[cfg(test)]
    pub(super) fn block_journal_for_test(&self) {
        let mut state = self.state.lock().unwrap();
        state.ops.journal.block("no-such-entry");
        note_journal(self, &state);
    }
    pub(super) fn available(&self) -> bool {
        !self.blocked.load(Ordering::Acquire)
    }
}
pub(super) fn capability(app: &App) -> bool {
    app.config.file_ops && app.config.write && app.fileops.as_ref().is_some_and(|r| r.available())
}
pub(super) fn failure(status: u16, kind: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"kind":kind,"message":kind,"expected":status<500})),
    )
        .into_response()
}
/// The folder list for the file dialogs: the plain read plus `moveTarget`, cleared with the
/// Core's own move rule. While a file action runs the runtime is busy; then every folder stays
/// offered and the operation itself refuses a protected one.
pub(super) async fn list_folders(app: &App) -> Option<Response> {
    let rt = app.fileops.clone().filter(|_| app.config.file_ops)?;
    let catalog_guard = match app.geometry.barrier.reader() {
        Ok(g) => g,
        Err(_) => return Some(crate::barrier::maintenance()),
    };
    let db_path = app.config.db_path.clone();
    let roots = app.config.roots.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _catalog_guard = catalog_guard;
        let conn = katalog_core::db::open_read_only(&db_path).map_err(|e| e.to_string())?;
        let mut folders = katalog_core::read::list_folders(&conn).map_err(|e| e.to_string())?;
        crate::folder_missing::annotate(&mut folders, &roots);
        if let Ok(state) = rt.state.try_lock() {
            for folder in &mut folders {
                folder.move_target = state.ops.context.accepts_moves_into(&folder.path);
            }
        }
        Ok::<_, String>(folders)
    })
    .await;
    Some(match result {
        Ok(Ok(folders)) => Json(folders).into_response(),
        _ => failure(500, "internal"),
    })
}
fn err(status: u16, kind: &str) -> Box<Response> {
    Box::new(failure(status, kind))
}
pub(super) fn core_error(e: fsops::Error) -> Box<Response> {
    use fsops::Error::*;
    err(
        match e {
            InvalidName | InvalidArguments => 400,
            NotFound => 404,
            Protected | HasCompanions | CompanionsConflict | CompanionsChanged => 409,
            CompanionLimit | CompanionContent => 422,
            CompanionType => 415,
            CompanionTooLarge => 413,
            UploadTimeout => 408,
            UploadLength => 400,
            InsufficientStorage => 507,
            RestartRequired => 503,
            Internal => 500,
            NotStarted => 409,
            _ => 409,
        },
        // The upload route names its two body errors like the model upload does.
        &match e {
            fsops::Error::UploadLength => "length_mismatch".to_owned(),
            _ => e.to_string(),
        },
    )
}
pub(super) fn retry(seconds: u64) -> Box<Response> {
    let mut r = failure(429, "rate_limited");
    r.headers_mut()
        .insert(header::RETRY_AFTER, seconds.to_string().parse().unwrap());
    Box::new(r)
}
/// "Remove folder from catalog" needs the password as soon as the folder (with all subfolders)
/// holds at least this many catalog entries, i.e. any entry at all.
pub(super) const FOLDER_REMOVE_PASSWORD_FROM: usize = 1;
/// A comparison with the disk, or one `remove_files_from_catalog` call, that removes at least
/// this many catalog entries needs the password.
pub(super) const REMOVAL_PASSWORD_FROM: usize = 50;
pub(super) fn budget_error(error: crate::fileops_safety::BudgetError) -> Box<Response> {
    match error {
        crate::fileops_safety::BudgetError::LimitExceeded => err(422, "limit_exceeded"),
        crate::fileops_safety::BudgetError::Retry(seconds) => retry(seconds),
    }
}
#[derive(Debug)]
enum Command {
    Rename(i64, String),
    Move(Vec<i64>, Option<i64>),
    Trash(Vec<i64>),
    Restore(i64),
    Permanent(i64, Option<String>),
    Start(usize, usize, Option<String>, Option<String>),
    Block(String),
    Create(i64, String),
    RenameFolder(i64, String),
    MoveFolder(i64, Option<i64>),
    RemoveFolder(i64, Option<String>),
    TrashFolderStart(i64),
    TrashFolderBlock(String),
    CompanionTrash(i64),
    CompanionRestore(i64),
    DiskPreview(disksync::Selection),
    DiskApplyStart(String, bool, Option<String>),
    DiskApplyBlock(String, u64),
    DatePreview(Vec<i64>, katalog_core::date_rename::DateSource),
    DateApply(Vec<katalog_core::date_rename::DateRenameItem>),
}
fn parse(command: &str, v: &Value) -> Result<Command, Box<Response>> {
    let obj = v.as_object().ok_or_else(|| err(400, "invalid_arguments"))?;
    let keys: &[&str] = match command {
        "rename_file" => &["fileId", "name"],
        "move_files_to_folder" => &["fileIds", "folderId"],
        "delete_files" => &["fileIds"],
        "restore_file" => &["fileId"],
        "delete_file_permanently" => &["fileId", "confirm", "password"],
        "empty_trash_start" => &[
            "expectedCount",
            "expectedCompanions",
            "maxDeletedAt",
            "password",
        ],
        "empty_trash_block" => &["token"],
        "create_folder" => &["parentId", "name"],
        "rename_folder" => &["folderId", "name"],
        "move_folder" => &["folderId", "newParentId"],
        "remove_folder_from_catalog" => &["folderId", "password"],
        "trash_folder_start" => &["folderId"],
        "trash_folder_block" => &["token"],
        "remove_companion" | "restore_companion" => &["companionId"],
        "disk_sync_preview" => &["newFiles", "missingModels", "danglingCompanions"],
        "disk_sync_apply_start" => &["token", "confirmRemoval", "password"],
        "disk_sync_apply_block" => &["token", "seq"],
        "preview_date_rename" => &["fileIds", "dateSource"],
        "apply_date_rename" => &["items"],
        _ => return Err(err(404, "unknown_command")),
    };
    if obj.keys().any(|k| !keys.contains(&k.as_str())) {
        return Err(err(422, "unknown_argument"));
    }
    let text = |key: &str| -> Result<String, Box<Response>> {
        v.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| err(400, "invalid_arguments"))
    };
    let id = |key: &str| -> Result<i64, Box<Response>> {
        let s = text(key)?;
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(err(400, "invalid_arguments"));
        }
        s.parse::<i64>()
            .ok()
            .filter(|i| *i > 0)
            .ok_or_else(|| err(400, "invalid_arguments"))
    };
    let nullable = |key: &str| -> Result<Option<i64>, Box<Response>> {
        if v.get(key) == Some(&Value::Null) {
            Ok(None)
        } else {
            id(key).map(Some)
        }
    };
    // Optional password: absent is `None` (the server then decides whether one is required).
    let optional_password = || -> Result<Option<String>, Box<Response>> {
        match v.get("password") {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(err(400, "invalid_arguments")),
        }
    };
    let ids = || -> Result<Vec<i64>, Box<Response>> {
        let values = v
            .get("fileIds")
            .and_then(Value::as_array)
            .ok_or_else(|| err(400, "invalid_arguments"))?;
        if values.is_empty() || values.len() > 200 {
            return Err(err(422, "limit_exceeded"));
        }
        let mut out = Vec::new();
        for value in values {
            let s = value
                .as_str()
                .ok_or_else(|| err(400, "invalid_arguments"))?;
            let n = s
                .parse::<i64>()
                .ok()
                .filter(|n| *n > 0 && s.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| err(400, "invalid_arguments"))?;
            if !out.contains(&n) {
                out.push(n)
            }
        }
        Ok(out)
    };
    Ok(match command {
        "rename_file" => Command::Rename(id("fileId")?, text("name")?),
        "move_files_to_folder" => {
            if v.get("folderId") == Some(&Value::Null) {
                return Err(err(422, "invalid_arguments"));
            }
            Command::Move(ids()?, Some(id("folderId")?))
        }
        "delete_files" => Command::Trash(ids()?),
        "restore_file" => Command::Restore(id("fileId")?),
        "delete_file_permanently" => {
            if v.get("confirm") != Some(&Value::Bool(true)) {
                return Err(err(422, "confirmation_required"));
            }
            Command::Permanent(id("fileId")?, optional_password()?)
        }
        "empty_trash_start" => Command::Start(
            v.get("expectedCount")
                .and_then(Value::as_u64)
                .and_then(|x| usize::try_from(x).ok())
                .ok_or_else(|| err(400, "invalid_arguments"))?,
            // Absent for a client that does not know removed companion files; it then
            // confirms none, and the snapshot refuses if there are some.
            match v.get("expectedCompanions") {
                None => 0,
                Some(x) => x
                    .as_u64()
                    .and_then(|x| usize::try_from(x).ok())
                    .ok_or_else(|| err(400, "invalid_arguments"))?,
            },
            match v.get("maxDeletedAt") {
                Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                _ => return Err(err(400, "invalid_arguments")),
            },
            optional_password()?,
        ),
        "empty_trash_block" => Command::Block(text("token")?),
        "create_folder" => Command::Create(id("parentId")?, text("name")?),
        "rename_folder" => Command::RenameFolder(id("folderId")?, text("name")?),
        "move_folder" => Command::MoveFolder(id("folderId")?, nullable("newParentId")?),
        "remove_folder_from_catalog" => {
            Command::RemoveFolder(id("folderId")?, optional_password()?)
        }
        "trash_folder_start" => Command::TrashFolderStart(id("folderId")?),
        "trash_folder_block" => Command::TrashFolderBlock(text("token")?),
        "remove_companion" => Command::CompanionTrash(id("companionId")?),
        "restore_companion" => Command::CompanionRestore(id("companionId")?),
        "disk_sync_preview" => Command::DiskPreview(disksync::parse_selection(v)?),
        "disk_sync_apply_start" => Command::DiskApplyStart(
            text("token")?,
            match v.get("confirmRemoval") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err(err(400, "invalid_arguments")),
            },
            optional_password()?,
        ),
        "disk_sync_apply_block" => Command::DiskApplyBlock(
            text("token")?,
            v.get("seq")
                .and_then(Value::as_u64)
                .ok_or_else(|| err(400, "invalid_arguments"))?,
        ),
        "preview_date_rename" => Command::DatePreview(ids()?, disksync::parse_date_source(v)?),
        "apply_date_rename" => Command::DateApply(disksync::parse_date_items(v)?),
        _ => unreachable!(),
    })
}
pub(super) fn valid_session(app: &App, current: &Session) -> bool {
    let mut data = app.data.lock().unwrap();
    cleanup(&mut data, app.clock.now());
    data.sessions.contains_key(&current.token) && data.auth.as_ref().is_some_and(|a| !a.must_change)
}
/// The deadline starts at the first operation check, i.e. after admission and
/// backups, so a slow backup cannot make the operation itself "not started".
/// SQLite hooks only read atomics and the clock, never the session mutex.
pub(super) fn operation_cancellation(
    app: &App,
    current: &Session,
) -> crate::fileops_cancel::Cancellation {
    let validity = current.validity.clone();
    let clock = app.clock.clone();
    let barrier = app.geometry.barrier.clone();
    deadline_cancellation(Duration::from_secs(20), move || {
        barrier.snapshot().state == crate::barrier::State::Open && validity.valid(clock.now())
    })
}
fn deadline_cancellation(
    limit: Duration,
    valid: impl Fn() -> bool + Send + Sync + 'static,
) -> crate::fileops_cancel::Cancellation {
    let started = std::sync::OnceLock::new();
    crate::fileops_cancel::Cancellation::new(move || {
        started.get_or_init(Instant::now).elapsed() < limit && valid()
    })
}
fn backup(app: &App, count: usize, event: bool) -> Result<(), Box<Response>> {
    let conn = app
        .writer
        .as_ref()
        .unwrap()
        .conn
        .lock()
        .map_err(|_| err(503, "restart_required"))?;
    app.fileops_safety
        .lock()
        .map_err(|_| err(503, "restart_required"))?
        .ensure_backups(&conn, &app.config.db_path, count, event, app.clock.now())
        .map_err(|_| err(503, "backup_failed"))
}
fn reserve(app: &App, kind: DestructiveKind, count: usize) -> Result<(), Box<Response>> {
    app.fileops_safety
        .lock()
        .map_err(|_| err(503, "restart_required"))?
        .reserve(kind, count, app.clock.now())
        .map_err(budget_error)
}
pub(super) async fn invoke(
    app: Arc<App>,
    current: Session,
    peer: String,
    command: String,
    args: Value,
    admission: tokio::sync::OwnedSemaphorePermit,
    progress: Arc<WriteProgress>,
) -> Response {
    if !app.config.file_ops {
        return failure(404, "fileops_disabled");
    }
    let Some(rt) = app.fileops.clone() else {
        return failure(503, "restart_required");
    };
    if !rt.available() {
        return rt.blocked_response();
    }
    let parsed = match parse(&command, &args) {
        Ok(v) => v,
        Err(r) => return *r,
    };
    match &parsed {
        Command::Rename(id, _) | Command::Restore(id) | Command::Permanent(id, _) => {
            progress.set_file_ids(&[*id])
        }
        Command::Move(ids, _) | Command::Trash(ids) => progress.set_file_ids(ids),
        _ => (),
    }
    // `Permanent` and `Start` always need the password. `RemoveFolder` and `DiskApplyStart`
    // only past their threshold (decided in `execute`), but a password that is sent is always
    // checked, so a wrong one never passes for "no password".
    let password = match &parsed {
        Command::Permanent(_, pw)
        | Command::Start(_, _, _, pw)
        | Command::RemoveFolder(_, pw)
        | Command::DiskApplyStart(_, _, pw) => pw.as_ref(),
        _ => None,
    };
    let mut verified = false;
    if let Some(pw) = password {
        let hash = app
            .data
            .lock()
            .unwrap()
            .auth
            .as_ref()
            .unwrap()
            .password_hash
            .clone();
        match verify_client(app.clone(), &peer, hash, pw.clone(), true).await {
            Ok(true) => verified = true,
            Ok(false) => return failure(403, "password_invalid"),
            Err(r) => return *r,
        }
    }
    // Permanent deletion: the password once per sign-in, checked here and not only in the browser.
    if matches!(parsed, Command::Permanent(..) | Command::Start(..)) {
        let mut data = app.data.lock().unwrap();
        let Some(session) = data.sessions.get_mut(&current.token) else {
            return failure(401, "session_expired");
        };
        session.delete_confirmed |= verified;
        if !session.delete_confirmed {
            return failure(403, "password_required");
        }
    }
    let catalog_guard = match app.geometry.barrier.writer() {
        Ok(g) => g,
        Err(_) => return crate::barrier::maintenance(),
    };
    let worker_rt = rt.clone();
    tokio::task::spawn_blocking(move || {
        let _catalog_guard = catalog_guard;
        let rt = worker_rt;
        let _admission = admission;
        // Acquire import gate BEFORE runtime/fileops mutex. Never app.changes.
        let _import = if let Some(upload) = &app.uploads {
            let Ok(p) = upload.active.clone().try_acquire_owned() else {
                return crate::write::retry(503);
            };
            match upload.store.has_importing() {
                Ok(false) => Some(p),
                Ok(true) => return crate::write::retry(503),
                Err(_) => {
                    rt.blocked.store(true, Ordering::Release);
                    return rt.blocked_response();
                }
            }
        } else {
            None
        };
        if !valid_session(&app, &current) {
            return failure(401, "session_expired");
        }
        let mut state = match rt.state.try_lock() {
            Ok(s) => s,
            Err(std::sync::TryLockError::WouldBlock) => return crate::write::retry(503),
            Err(_) => {
                rt.blocked.store(true, Ordering::Release);
                return rt.blocked_response();
            }
        };
        if !rt.available() || state.ops.journal.is_blocked() {
            return rt.blocked_response();
        }
        let cancellation = operation_cancellation(&app, &current);
        let check = cancellation.clone();
        let allowed = move || check.allowed();
        let result = execute(
            &app,
            &current,
            &progress,
            parsed,
            &mut state,
            allowed,
            cancellation,
            verified,
        );
        if state.ops.journal.is_blocked() {
            *rt.op_ids.lock().unwrap() = state.ops.journal.pending_manual_op_ids();
            rt.blocked.store(true, Ordering::Release)
        }
        if let Some(upload) = &app.uploads {
            upload.changed_blocking();
        }
        match result {
            Ok(v) => {
                let completed = completed_items(&command, &v);
                progress.completed_items.store(completed, Ordering::Relaxed);
                Json(v).into_response()
            }
            Err(r) => *r,
        }
    })
    .await
    .unwrap_or_else(|_| {
        rt.blocked.store(true, Ordering::Release);
        failure(503, "restart_required")
    })
}
#[cfg(test)]
pub(super) static DISCONNECTED_ROOT: std::sync::OnceLock<std::path::PathBuf> =
    std::sync::OnceLock::new();
#[cfg(test)]
pub(super) static SLOW_ROOTS: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());

/// Leaves room within the 30-second request limit of file commands. Sleeping
/// disks may need many seconds; a dead share usually reports its own error sooner.
const COMMAND_PROBE: Duration = Duration::from_secs(25);
/// Uploads and import jobs have no short request limit.
pub(super) const TRANSFER_PROBE: Duration = Duration::from_secs(60);

/// Keep the first filesystem error. Retrying at every ancestor on a disconnected
/// share can use the entire request deadline before the operation even starts.
pub(crate) fn root_empty(root: &std::path::Path) -> Result<bool, ErrorCode> {
    use katalog_core::file_error::FileError;
    match inspect_root(root) {
        Ok(empty) => Ok(empty),
        Err(e) if FileError::classify(&e) == FileError::Offline => Err(ErrorCode::StorageOffline),
        // Missing subfolders and non-UTF8 names keep their existing handling.
        Err(_) => Ok(false),
    }
}

fn inspect_root(root: &std::path::Path) -> std::io::Result<bool> {
    #[cfg(test)]
    if DISCONNECTED_ROOT.get().is_some_and(|path| path == root) {
        return Err(std::io::Error::from_raw_os_error(libc::EHOSTDOWN));
    }
    #[cfg(test)]
    if SLOW_ROOTS.lock().unwrap().iter().any(|path| path == root) {
        std::thread::sleep(Duration::from_secs(14));
    }
    let dir = katalog_core::upload_fs::Directory::open(root)?;
    for name in dir.iter_names()? {
        if name? != fsops::TRASH {
            return Ok(false);
        }
    }
    Ok(true)
}

fn bounded_probe(
    deadline: Instant,
    read: impl FnOnce() -> Result<bool, ErrorCode> + Send + 'static,
) -> Result<bool, ErrorCode> {
    // Only the read can outlive the deadline. No write permission or DB handle
    // crosses into this thread. Bound stuck probes as well as the wait.
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(16);
    let permit = SLOTS.try_acquire().map_err(|_| ErrorCode::StorageBusy)?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("catalog-root".into())
        .spawn(move || {
            let _permit = permit;
            let _ = tx.send(read());
        })
        .map_err(|_| ErrorCode::StorageBusy)?;
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| ErrorCode::StorageTimeout)?
}

pub(super) fn catalog_roots(
    config: &Config,
    conn: &rusqlite::Connection,
) -> Result<Vec<std::path::PathBuf>, katalog_core::import::ImportError> {
    let folders = katalog_core::db::list_folders(conn)?;
    let mut roots = config.file_roots.clone();
    roots.extend(
        folders
            .into_iter()
            .filter(|f| f.parent_id.is_none())
            .map(|f| std::path::PathBuf::from(f.path))
            .filter(|root| config.file_roots.iter().any(|r| root.starts_with(r))),
    );
    roots.sort();
    roots.dedup();
    Ok(roots)
}

pub(super) fn unmounted(root: &std::path::Path) -> katalog_core::import::ImportError {
    katalog_core::import::ImportError::coded_with(
        ErrorCode::CatalogRootNotMounted,
        [root.file_name().unwrap_or_default().to_string_lossy()],
    )
}

/// An empty mount point can still accept writes. Only inspect ancestors
/// of this destination inside the configured boundary. The server creates
/// its own trash folder at startup, so it is not evidence of a mounted share.
pub(super) fn check_destination(
    config: &Config,
    target: &std::path::Path,
    wait: Duration,
) -> Result<(), katalog_core::import::ImportError> {
    use katalog_core::{db, import::ImportError};
    use std::path::Path;
    let conn = db::open_read_only(&config.db_path)?;
    let deadline = Instant::now() + wait;
    for root in catalog_roots(config, &conn)? {
        if !target.starts_with(&root) {
            continue;
        }
        let path = root.clone();
        let empty =
            bounded_probe(deadline, move || root_empty(&path)).map_err(ImportError::coded)?;
        if empty
            && db::list_issue_rows(&conn)?
                .iter()
                .any(|row| Path::new(&row.path).starts_with(&root))
        {
            return Err(unmounted(&root));
        }
    }
    Ok(())
}

fn guard_target(app: &App, path: &std::path::Path) -> Result<(), Box<Response>> {
    guard_target_within(app, path, COMMAND_PROBE)
}

pub(super) fn guard_target_within(
    app: &App,
    path: &std::path::Path,
    wait: Duration,
) -> Result<(), Box<Response>> {
    check_destination(&app.config, path, wait).map_err(|e| {
        if e.message == ErrorCode::CatalogRootNotMounted.as_str() {
            boxed_coded(409, ErrorCode::CatalogRootNotMounted, &e.params)
        } else if e.message == ErrorCode::StorageOffline.as_str() {
            core_error(fsops::Error::StorageOffline)
        } else if e.message == ErrorCode::StorageTimeout.as_str() {
            boxed_coded(408, ErrorCode::StorageTimeout, &[])
        } else if e.message == ErrorCode::StorageBusy.as_str() {
            boxed_coded(503, ErrorCode::StorageBusy, &[])
        } else {
            err(500, "internal")
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn execute(
    app: &App,
    current: &Session,
    progress: &WriteProgress,
    parsed: Command,
    state: &mut RuntimeState,
    mut allowed: impl FnMut() -> bool,
    cancellation: crate::fileops_cancel::Cancellation,
    // The request carried a password that was just checked and is correct.
    verified: bool,
) -> Result<Value, Box<Response>> {
    let now = app.clock.now();
    let ops = &mut state.ops;
    if matches!(
        &parsed,
        Command::Rename(..)
            | Command::Restore(..)
            | Command::Move(..)
            | Command::Create(..)
            | Command::RenameFolder(..)
            | Command::MoveFolder(..)
            | Command::CompanionRestore(..)
    ) && !allowed()
    {
        return Err(err(409, "not_started"));
    }
    match &parsed {
        Command::Restore(id) => {
            guard_target(app, ops.state(*id).map_err(core_error)?.path.as_ref())?
        }
        Command::Create(id, _) | Command::Move(_, Some(id)) | Command::MoveFolder(_, Some(id)) => {
            use rusqlite::OptionalExtension;
            let path: Option<String> = ops
                .db
                .with_conn(|conn| {
                    Ok(conn
                        .query_row("SELECT path FROM folders WHERE id=?1", [id], |r| r.get(0))
                        .optional()?)
                })
                .map_err(core_error)?;
            if let Some(path) = path {
                guard_target(app, path.as_ref())?;
            }
        }
        _ => {}
    }
    let unit = |r: fsops::Result<()>| r.map(|_| Value::Null).map_err(core_error);
    match parsed {
        Command::Rename(id, name) => unit(ops.rename_file(id, &name)),
        Command::Restore(id) => ops.restore_file(id).map_err(core_error).map(|()| {
            // Companions that stayed in the trash are the one thing the caller must hear about.
            match ops.outcome.kept_in_trash {
                0 => Value::Null,
                n => json!({"companions_kept_in_trash": n}),
            }
        }),
        Command::Move(ids, folder) => ops
            .move_files_to_folder(&ids, folder, allowed)
            .map(|r| json!(r))
            .map_err(core_error),
        Command::Trash(ids) => {
            let count = eligible(ops, &ids, None, false)?;
            reserve(app, DestructiveKind::Trash, count)?;
            backup(app, count, false)?;
            progress.set_file_ids(&ids);
            ops.delete_files(&ids, allowed)
                .map(|r| json!(r))
                .map_err(core_error)
        }
        Command::Permanent(id, _) => {
            let row = ops.state(id).map_err(core_error)?;
            if row.deleted_at.is_none() {
                return Err(core_error(fsops::Error::Conflict));
            }
            reserve(app, DestructiveKind::Permanent, 1)?;
            backup(app, 1, false)?;
            if !allowed() {
                return Ok(json!({"id":id.to_string(),"ok":false,"kind":"not_started"}));
            }
            progress.set_file_ids(&[id]);
            ops.delete_file_permanently(id)
                .map(|r| json!(r))
                .map_err(core_error)
        }
        Command::Create(parent, name) => ops
            .create_folder(Some(parent), &name)
            .map(|id| json!(id.to_string()))
            .map_err(|error| {
                if matches!(error, fsops::Error::Conflict)
                    && create_target_exists(ops, parent, &name).unwrap_or(false)
                {
                    err(409, "folder_exists")
                } else {
                    core_error(error)
                }
            }),
        Command::RenameFolder(id, name) => unit(ops.rename_folder(id, &name)),
        Command::MoveFolder(id, parent) => unit(ops.move_folder(id, parent)),
        Command::RemoveFolder(id, _) => {
            ops.folder_removal_summary(id).map_err(core_error)?;
            let ids = folder_ids(app, id)?;
            // Before any budget, backup or change: a folder that holds catalog entries is only
            // removed with the password (an empty folder, or one of empty subfolders, is not).
            if ids.len() >= FOLDER_REMOVE_PASSWORD_FROM && !verified {
                return Err(err(403, "password_required"));
            }
            progress.set_file_ids(&ids);
            app.fileops_safety
                .lock()
                .map_err(|_| err(503, "restart_required"))?
                .reserve_folder(ids.len(), now)
                .map_err(budget_error)?;
            backup(app, ids.len().max(1), true)?;
            if !allowed() {
                return Err(err(409, "not_started"));
            }
            progress.set_file_ids(&ids);
            ops.db.cancellation = Some(cancellation.clone());
            let result = ops.remove_folder_from_catalog(id);
            ops.db.cancellation = None;
            if cancellation.interrupted() {
                return Err(err(409, "not_started"));
            }
            result.map(|v| json!(v)).map_err(core_error)
        }
        Command::TrashFolderStart(id) => {
            let snapshot = ops.folder_trash_snapshot(id).map_err(core_error)?;
            let count = snapshot.remaining();
            progress.set_file_ids(snapshot.ids());
            reserve_folder_trash(app, count, now)?;
            backup(app, count.max(1), true)?;
            if !allowed() {
                return Err(err(409, "not_started"));
            }
            state
                .folder_snapshots
                .retain(|_, s| now.saturating_sub(s.created) < 3600);
            if state.folder_snapshots.len() >= 100 {
                return Err(err(503, "snapshot_capacity"));
            }
            let token = random_token()?;
            state.folder_snapshots.insert(
                token.clone(),
                FolderSnapshot {
                    session: current.token.clone(),
                    created: now,
                    snapshot,
                },
            );
            Ok(json!({"token":token,"remaining":count}))
        }
        Command::TrashFolderBlock(token) => {
            let snap = state
                .folder_snapshots
                .get_mut(&token)
                .filter(|s| s.session == current.token && now.saturating_sub(s.created) < 3600)
                .ok_or_else(|| err(404, "snapshot_not_found"))?;
            progress.set_file_ids(snap.snapshot.next_block_ids());
            app.fileops_safety
                .lock()
                .map_err(|_| err(503, "restart_required"))?
                .reserve_folder_trash_block(now)
                .map_err(retry)?;
            let count = eligible(ops, snap.snapshot.next_block_ids(), None, false)?;
            backup(app, count, false)?;
            let block = ops
                .folder_trash_block(&mut snap.snapshot, allowed)
                .map_err(core_error)?;
            if block.remaining == 0 {
                state.folder_snapshots.remove(&token);
            }
            Ok(json!(block))
        }
        Command::CompanionTrash(id) => {
            // Refusals (unknown, already removed, model in the trash) spend no budget or backup.
            let (row, model) = ops.companion_subject(id).map_err(core_error)?;
            if row.deleted_at.is_some() || model.deleted_at.is_some() {
                return Err(core_error(fsops::Error::Conflict));
            }
            reserve(app, DestructiveKind::Trash, 1)?;
            backup(app, 1, false)?;
            if !allowed() {
                return Err(err(409, "not_started"));
            }
            progress.set_file_ids(&[model.id]);
            progress.set_companion_ids(&[id]);
            unit(ops.trash_companion(id))
        }
        Command::CompanionRestore(id) => {
            let (_, model) = ops.companion_subject(id).map_err(core_error)?;
            guard_target(app, model.path.as_ref())?;
            progress.set_file_ids(&[model.id]);
            progress.set_companion_ids(&[id]);
            unit(ops.restore_companion(id))
        }
        Command::DiskPreview(selection) => disksync::preview(app, current, state, selection, now),
        Command::DiskApplyStart(token, confirm, _) => disksync::apply_start(
            app,
            current,
            progress,
            state,
            &token,
            confirm,
            verified,
            now,
            &mut allowed,
        ),
        Command::DiskApplyBlock(token, seq) => disksync::apply_block(
            app,
            current,
            progress,
            state,
            &token,
            seq,
            now,
            &mut allowed,
        ),
        Command::DatePreview(ids, source) => disksync::date_preview(state, &ids, source),
        Command::DateApply(items) => {
            disksync::date_apply(app, progress, state, items, &mut allowed)
        }
        Command::Start(count, companions, cutoff, _) => {
            let snapshot = ops
                .empty_trash_snapshot_with(count, companions, cutoff.as_deref())
                .map_err(core_error)?;
            app.fileops_safety
                .lock()
                .map_err(|_| err(503, "restart_required"))?
                .reserve_empty_start(now)
                .map_err(retry)?;
            if snapshot.remaining() == 0 {
                // Nothing emptiable (e.g. only entries with companions): no item limit, no backup, no token.
                return Ok(json!({"token":"","remaining":0}));
            }
            let cutoff_time = cutoff
                .as_deref()
                .map(chrono::DateTime::parse_from_rfc3339)
                .transpose()
                .map_err(|_| err(400, "invalid_arguments"))?;
            let ids = snapshot.ids();
            progress.set_file_ids(ids);
            progress.set_companion_ids(snapshot.loose_ids());
            backup(app, count + companions, true)?;
            if !allowed() {
                return Err(err(409, "not_started"));
            }
            state
                .snapshots
                .retain(|_, s| now.saturating_sub(s.created) < 3600);
            if state.snapshots.len() >= 100 {
                return Err(err(503, "snapshot_capacity"));
            }
            let token = random_token()?;
            state.snapshots.insert(
                token.clone(),
                Snapshot {
                    session: current.token.clone(),
                    created: now,
                    snapshot,
                    cutoff: cutoff_time,
                },
            );
            Ok(json!({"token":token,"remaining":count + companions}))
        }
        Command::Block(token) => {
            let snap = state
                .snapshots
                .get_mut(&token)
                .filter(|s| s.session == current.token && now.saturating_sub(s.created) < 3600)
                .ok_or_else(|| err(404, "snapshot_not_found"))?;
            progress.set_file_ids(snap.snapshot.next_block_ids());
            progress.set_companion_ids(snap.snapshot.next_loose_block_ids());
            app.fileops_safety
                .lock()
                .map_err(|_| err(503, "restart_required"))?
                .reserve_empty_block(now)
                .map_err(retry)?;
            app.fileops_safety
                .lock()
                .map_err(|_| err(503, "restart_required"))?
                .reserve_empty_block_items(snap.snapshot.remaining().min(200), now)
                .map_err(budget_error)?;
            let count = eligible(ops, snap.snapshot.next_block_ids(), snap.cutoff, true)?
                + snap.snapshot.next_loose_block_ids().len();
            backup(app, count, false)?;
            let results = ops
                .empty_trash(&mut snap.snapshot, allowed)
                .map_err(core_error)?;
            // Companion row ids ("c<id>" in the results) were logged with the block, before it ran.
            let ids: Vec<i64> = results.iter().filter_map(|r| r.id.parse().ok()).collect();
            progress.set_file_ids(&ids);
            let remaining = snap.snapshot.remaining();
            if remaining == 0 {
                state.snapshots.remove(&token);
            }
            Ok(json!({"results":results,"remaining":remaining}))
        }
    }
}
/// Charges the whole folder to the folder budget once, so the blocks that follow are not
/// refused by the 200-per-window limit of single deletions.
fn reserve_folder_trash(app: &App, count: usize, now: u64) -> Result<(), Box<Response>> {
    app.fileops_safety
        .lock()
        .map_err(|_| err(503, "restart_required"))?
        .reserve_folder(count, now)
        .map_err(budget_error)
}
// A stale catalog row can cause the same conflict as an occupied name. Check
// the actual entry through the same confined directory handles as create_folder.
fn create_target_exists(ops: &mut Ops, parent: i64, name: &str) -> fsops::Result<bool> {
    let name = fsops::validate_name(name)?;
    let folder: String = ops.db.with_conn(|conn| {
        Ok(
            conn.query_row("SELECT path FROM folders WHERE id=?1", [parent], |r| {
                r.get(0)
            })?,
        )
    })?;
    let path = std::path::Path::new(&folder).join(name);
    let target = ops.context.resolve(
        path.to_str().ok_or(fsops::Error::PathUnresolvable)?,
        fsops::Access::Directory,
    )?;
    Ok(target.parent.entry_identity(&target.name).is_ok())
}

pub(super) fn folder_ids(app: &App, id: i64) -> Result<Vec<i64>, Box<Response>> {
    let conn = app
        .writer
        .as_ref()
        .unwrap()
        .conn
        .lock()
        .map_err(|_| err(503, "restart_required"))?;
    let mut stmt=conn.prepare(&format!("{} SELECT id FROM files WHERE folder_id IN (SELECT id FROM subtree) AND deleted_at IS NULL",katalog_core::db::FOLDER_SUBTREE_CTE)).map_err(|_|err(500,"internal"))?;
    let result = stmt
        .query_map([id], |r| r.get(0))
        .map_err(|_| err(500, "internal"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| err(500, "internal"));
    result
}

fn eligible(
    ops: &mut Ops,
    ids: &[i64],
    cutoff: Option<chrono::DateTime<chrono::FixedOffset>>,
    trash: bool,
) -> Result<usize, Box<Response>> {
    let mut count = 0;
    for id in ids {
        match ops.state(*id) {
            // Blocked items only produce a refusal; they must not spend limits or backups.
            Ok(_) if ops.blocked_by_companions(*id).map_err(core_error)? => (),
            Ok(row) => {
                if trash {
                    if let Some(time) = row.deleted_at {
                        let parsed = chrono::DateTime::parse_from_rfc3339(&time)
                            .map_err(|_| err(409, "changed"))?;
                        if cutoff.is_some_and(|c| parsed <= c) {
                            count += 1
                        }
                    }
                } else if row.deleted_at.is_none() {
                    count += 1
                }
            }
            Err(fsops::Error::NotFound) => (),
            Err(e) => return Err(core_error(e)),
        }
    }
    Ok(count)
}

fn completed_items(command: &str, v: &Value) -> u64 {
    if command == "empty_trash_start"
        || command == "trash_folder_start"
        || command == "disk_sync_preview"
        || command == "disk_sync_apply_start"
    {
        0
    } else if command == "apply_date_rename" {
        v.as_array()
            .map(|r| {
                r.iter()
                    .filter(|e| e.get("status").and_then(Value::as_str) == Some("renamed"))
                    .count() as u64
            })
            .unwrap_or(0)
    } else if command == "preview_date_rename" {
        0
    } else if let Some(results) = v
        .as_array()
        .or_else(|| v.get("results").and_then(Value::as_array))
    {
        results
            .iter()
            .filter(|r| r.get("ok") == Some(&Value::Bool(true)))
            .count() as u64
    } else if command == "remove_folder_from_catalog" {
        v.get("modelCount").and_then(Value::as_u64).unwrap_or(0)
            + v.get("folderCount").and_then(Value::as_u64).unwrap_or(0)
    } else if v.get("kind").is_some() {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod audit_count_tests {
    use super::*;
    #[test]
    fn folder_audit_counts_actual_camel_case_core_dto() {
        let dto = serde_json::to_value(fsops::FolderRemovalCount {
            model_count: 3,
            folder_count: 2,
            file_ids: vec!["7".into()],
        })
        .unwrap();
        assert_eq!(dto, json!({"modelCount":3,"folderCount":2,"fileIds":["7"]}));
        assert_eq!(completed_items("remove_folder_from_catalog", &dto), 5);
    }
}

#[cfg(test)]
mod deadline_tests {
    use super::*;
    #[test]
    fn deadline_starts_at_first_check_not_at_creation() {
        let c = deadline_cancellation(Duration::from_millis(150), || true);
        // A slow backup between creation and the first check must not count.
        std::thread::sleep(Duration::from_millis(250));
        assert!(c.allowed());
        std::thread::sleep(Duration::from_millis(250));
        assert!(!c.allowed());
    }
    #[test]
    fn revoked_validity_stops_even_inside_deadline() {
        let valid = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let v = valid.clone();
        let c = deadline_cancellation(Duration::from_secs(20), move || {
            v.load(std::sync::atomic::Ordering::Acquire)
        });
        assert!(c.allowed());
        valid.store(false, std::sync::atomic::Ordering::Release);
        assert!(!c.allowed());
    }
}

/// Reads the pieces of a streamed body that the async side hands over.
struct BodyReader {
    chunks: tokio::sync::mpsc::Receiver<std::io::Result<axum::body::Bytes>>,
    current: axum::body::Bytes,
}
impl std::io::Read for BodyReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if !self.current.is_empty() {
                let n = self.current.len().min(buf.len());
                buf[..n].copy_from_slice(&self.current.split_to(n));
                return Ok(n);
            }
            match self.chunks.blocking_recv() {
                Some(Ok(bytes)) => self.current = bytes,
                Some(Err(e)) => return Err(e),
                None => return Ok(0),
            }
        }
    }
}

/// Hands the body to the blocking side piece by piece. Waiting for the runtime does not
/// count as idle time; a body that sends nothing for a minute, or that breaks off, ends
/// the stream with an error the core turns into `upload_timeout` / `length_mismatch`.
async fn pump(
    body: Body,
    chunks: tokio::sync::mpsc::Sender<std::io::Result<axum::body::Bytes>>,
    idle: Duration,
) {
    use hyper::body::Body as _;
    use std::io::{Error, ErrorKind};
    let mut body = body;
    let end = tokio::time::Instant::now() + Duration::from_secs(6 * 3600);
    loop {
        let frame = tokio::time::timeout_at(
            (tokio::time::Instant::now() + idle).min(end),
            std::future::poll_fn(|cx| std::pin::Pin::new(&mut body).poll_frame(cx)),
        )
        .await;
        let data = match frame {
            Err(_) => {
                let _ = chunks.send(Err(Error::from(ErrorKind::TimedOut))).await;
                return;
            }
            Ok(None) => return,
            Ok(Some(Err(_))) => {
                let _ = chunks
                    .send(Err(Error::from(ErrorKind::ConnectionReset)))
                    .await;
                return;
            }
            Ok(Some(Ok(frame))) => match frame.into_data() {
                Ok(data) => data,
                Err(_) => continue,
            },
        };
        if chunks.send(Ok(data)).await.is_err() {
            return;
        }
    }
}

/// How long a body may stall before the upload is given up.
pub(super) const COMPANION_IDLE: Duration = Duration::from_secs(60);

/// The import gate: file operations and imports exclude each other. `wait` allows a short
/// wait for it, used where giving up would throw away an upload that is already on disk.
fn import_gate(
    app: &App,
    rt: &Runtime,
    wait: bool,
) -> Result<Option<tokio::sync::OwnedSemaphorePermit>, Box<Response>> {
    let Some(upload) = &app.uploads else {
        return Ok(None);
    };
    let mut tries = if wait { 300 } else { 1 };
    let permit = loop {
        match upload.active.clone().try_acquire_owned() {
            Ok(p) => break p,
            Err(_) if tries > 1 => {
                tries -= 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return Err(Box::new(crate::write::retry(503))),
        }
    };
    match upload.store.has_importing() {
        Ok(false) => Ok(Some(permit)),
        Ok(true) => Err(Box::new(crate::write::retry(503))),
        Err(_) => {
            rt.blocked.store(true, Ordering::Release);
            Err(Box::new(rt.blocked_response()))
        }
    }
}

/// Writes one uploaded companion file. The runtime and the import gate are held only to
/// start the job and to finish it; the body itself streams into the temporary file with
/// neither held, so other file operations go on while a large file arrives.
#[allow(clippy::too_many_arguments)]
pub(super) async fn add_companion(
    app: Arc<App>,
    current: Session,
    file_id: i64,
    name: String,
    length: u64,
    body: Body,
    progress: Arc<WriteProgress>,
    admission: tokio::sync::OwnedSemaphorePermit,
    idle: Duration,
) -> Response {
    if !app.config.file_ops {
        return failure(404, "fileops_disabled");
    }
    let Some(rt) = app.fileops.clone() else {
        return failure(503, "restart_required");
    };
    if !rt.available() {
        return rt.blocked_response();
    }
    let Ok(slot) = rt.companion_slot.clone().try_acquire_owned() else {
        let mut r = failure(503, "upload_busy");
        r.headers_mut()
            .insert(header::RETRY_AFTER, "5".parse().unwrap());
        return r;
    };
    progress.set_file_ids(&[file_id]);
    let (sender, chunks) = tokio::sync::mpsc::channel(4);
    let catalog_guard = match app.geometry.barrier.writer() {
        Ok(g) => g,
        Err(_) => return crate::barrier::maintenance(),
    };
    let pumping = tokio::spawn(pump(body, sender, idle));
    let max = app.config.companion_max_bytes;
    let worker_rt = rt.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _catalog_guard = catalog_guard;
        let rt = worker_rt;
        let (_admission, _slot) = (admission, slot);
        let mut reader = BodyReader {
            chunks,
            current: Default::default(),
        };
        // The name and the head of the body are judged before anything is locked or made.
        if let Err(e) = fsops::prepare_companion_name(&name, length, max) {
            return *core_error(e);
        }
        let head = match fsops::read_companion_head(length, &mut reader) {
            Ok(h) => h,
            Err(e) => return *core_error(e),
        };
        let mut pending = {
            let _import = match import_gate(&app, &rt, false) {
                Ok(p) => p,
                Err(r) => return *r,
            };
            if !valid_session(&app, &current) {
                return failure(401, "session_expired");
            }
            let mut state = match rt.state.try_lock() {
                Ok(s) => s,
                Err(std::sync::TryLockError::WouldBlock) => return crate::write::retry(503),
                Err(_) => {
                    rt.blocked.store(true, Ordering::Release);
                    return rt.blocked_response();
                }
            };
            if !rt.available() || state.ops.journal.is_blocked() {
                return rt.blocked_response();
            }
            let begun = state
                .ops
                .begin_companion_add(file_id, &name, length, max, &head);
            note_journal(&rt, &state);
            match begun {
                Ok(p) => p,
                Err(e) => return *core_error(e),
            }
        };
        let streamed = fsops::stream_companion(&mut pending, &mut reader);
        // Also for an undo: it may remove a folder, which an import must not see half-way. If the gate
        // stays busy the undo goes ahead without it, since it only touches the upload's own files.
        let gate = import_gate(&app, &rt, true);
        let mut state = match rt.state.lock() {
            Ok(s) => s,
            Err(_) => {
                rt.blocked.store(true, Ordering::Release);
                return rt.blocked_response();
            }
        };
        let result = match (streamed, gate) {
            (Err(e), _) => Err(state.ops.abort_companion_add(pending, e)),
            (Ok(()), Err(busy)) => {
                state
                    .ops
                    .abort_companion_add(pending, fsops::Error::NotStarted);
                note_journal(&rt, &state);
                return *busy;
            }
            (Ok(()), Ok(_import)) if state.ops.journal.is_blocked() => {
                return rt.blocked_response()
            }
            (Ok(()), Ok(_import)) => {
                // A session that ended during the upload must not leave a file behind.
                let mut allowed = || valid_session(&app, &current);
                state.ops.place_companion(pending, &mut allowed)
            }
        };
        note_journal(&rt, &state);
        match result {
            Ok(added) => {
                progress.set_companion_ids(&[added.id]);
                progress.completed_items.store(1, Ordering::Relaxed);
                Json(json!({
                    "id": added.id.to_string(),
                    "fileId": added.file_id.to_string(),
                    "name": added.name,
                    "kind": added.kind.as_str(),
                    "sizeBytes": added.size,
                }))
                .into_response()
            }
            Err(fsops::Error::NotStarted) if !valid_session(&app, &current) => {
                failure(401, "session_expired")
            }
            Err(e) => *core_error(e),
        }
    })
    .await
    .unwrap_or_else(|_| {
        rt.blocked.store(true, Ordering::Release);
        failure(503, "restart_required")
    });
    pumping.abort();
    result
}

/// Tells the runtime when the journal gave up, so that the next request is refused.
fn note_journal(rt: &Runtime, state: &RuntimeState) {
    if state.ops.journal.is_blocked() {
        *rt.op_ids.lock().unwrap() = state.ops.journal.pending_manual_op_ids();
        rt.blocked.store(true, Ordering::Release)
    }
}

#[test]
fn a_slow_root_is_not_offline_and_the_probe_cannot_start_a_write() {
    let (release, wait) = std::sync::mpsc::channel();
    let result = bounded_probe(Instant::now() + Duration::from_millis(20), move || {
        wait.recv().unwrap();
        Ok(false)
    });
    assert_eq!(result, Err(ErrorCode::StorageTimeout));
    release.send(()).unwrap();
    assert_eq!(
        bounded_probe(Instant::now() + Duration::from_secs(2), || Ok(false)),
        Ok(false)
    );
}
