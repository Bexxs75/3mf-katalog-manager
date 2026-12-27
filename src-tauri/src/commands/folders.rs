use super::*;

pub(super) use katalog_core::import::file_names::SETTING_CATALOG_BASE_DIR;

#[tauri::command]
pub fn list_folders(state: State<AppState>) -> CmdResult<Vec<FolderDto>> {
    let (mut dtos, folders) = {
        let conn = lock_db(&state)?;
        (
            katalog_core::read::list_folders(&conn).map_err(CmdError::from)?,
            db::list_folders(&conn).map_err(|e| e.to_string())?,
        )
    };
    // Disk access happens after the catalog lock is released: a slow network drive must not block it.
    let missing = disk_sync::missing_folder_ids(&folders);
    for dto in &mut dtos {
        dto.missing = dto.id.parse().is_ok_and(|id: i64| missing.contains(&id));
    }
    Ok(dtos)
}
/// `name` ends up in `join`/`with_file_name` and must be a single harmless path
/// component: "../../etc/x" or "/etc/x" would otherwise create outside the
/// catalog, just by typing text (CWE-22).
pub(super) fn validate_folder_name(name: &str) -> CmdResult<()> {
    katalog_core::folder_create::validate_folder_name(name).map_err(Into::into)
}
/// Creates a real folder on disk (below an existing folder, or - with
/// `parent_id: None` - below a base directory the user picked in a dialog) and a
/// matching `folders` row. Fails if the target already exists (`std::fs::create_dir`,
/// not `create_dir_all`).
#[tauri::command]
pub async fn create_folder(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    parent_id: Option<String>,
    name: String,
) -> CmdResult<Option<FolderDto>> {
    validate_folder_name(&name)?;
    let parent: Option<i64> = parent_id
        .map(|s| {
            s.parse::<i64>()
                .map_err(|_| "invalid folder id".to_string())
        })
        .transpose()?;

    // The catalog lock is taken only for the database read below, never while the native folder
    // dialog is open: anything else that needs the database during the dialog (macOS froze with the
    // main thread waiting on the mutex after the dialog closed, #198) would wait on a modal dialog.
    let new_dir = match parent {
        Some(pid) => {
            let conn = lock_db(&state)?;
            new_dir_below_parent(&conn, pid, &name)?
        }
        None => {
            let picked = app.dialog().file().blocking_pick_folder();
            let Some(picked) = picked else {
                return Ok(None);
            };
            target_in_picked(&picked.into_path().map_err(|e| e.to_string())?, &name)
        }
    };

    let conn = lock_db(&state)?;
    super::check_catalog_root(&conn, &new_dir)?;
    create_folder_with_conn(&conn, parent, name, &new_dir, &state.sensitive_dirs).map(Some)
}

/// Target path of a new folder in the directory the user picked for it. A picked folder that
/// already carries the new name (navigated into, or created in the dialog) is the target itself,
/// not the place for another one of the same name (`Technik\Technik`, #198).
fn target_in_picked(picked: &Path, name: &str) -> PathBuf {
    // Windows (NTFS) and macOS (APFS) are case-insensitive by default, Linux is not.
    target_in_picked_with(picked, name, cfg!(any(windows, target_os = "macos")))
}

/// [`target_in_picked`] with the file system's case sensitivity as a parameter (testable on any
/// platform): `technik` and a picked `Technik` are the same folder where names ignore case.
fn target_in_picked_with(picked: &Path, name: &str, case_insensitive: bool) -> PathBuf {
    let same_name = picked.file_name().is_some_and(|last| {
        let last = last.to_string_lossy();
        if case_insensitive {
            last.to_lowercase() == name.to_lowercase()
        } else {
            last == name
        }
    });
    if same_name {
        picked.to_path_buf()
    } else {
        picked.join(name)
    }
}

/// Target path of a new folder below the catalog folder `pid`.
pub(super) fn new_dir_below_parent(conn: &Connection, pid: i64, name: &str) -> CmdResult<PathBuf> {
    katalog_core::folder_create::new_dir_below_parent(conn, pid, name).map_err(Into::into)
}

/// The disk access of "create folder" (core trait) on top of the desktop's `Fs` boundary.
struct FolderFs<'a>(&'a dyn Fs);

impl katalog_core::folder_create::CreateFolderFs for FolderFs<'_> {
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.0.canonicalize(path)
    }
    fn exists(&self, path: &Path) -> bool {
        self.0.exists(path)
    }
    fn create_dir(&self, path: &Path) -> std::io::Result<()> {
        self.0.create_dir(path)
    }
}

/// Creation after path selection, without UI state so disk/DB outcomes are testable.
pub(super) fn create_folder_with_conn(
    conn: &Connection,
    parent: Option<i64>,
    name: String,
    new_dir: &Path,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<FolderDto> {
    create_folder_with_conn_fs(conn, &RealFs, parent, name, new_dir, sensitive_dirs)
}

/// [`create_folder_with_conn`] with the file system passed in (tests fail a step on purpose).
fn create_folder_with_conn_fs(
    conn: &Connection,
    fs: &dyn Fs,
    parent: Option<i64>,
    name: String,
    new_dir: &Path,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<FolderDto> {
    katalog_core::folder_create::create_folder(
        conn,
        &FolderFs(fs),
        parent,
        name,
        new_dir,
        sensitive_dirs,
    )
    .map_err(Into::into)
}
#[cfg(test)]
fn map_create_folder_error(error: std::io::Error, path: &Path) -> CmdError {
    katalog_core::folder_create::map_create_folder_error(error, path).into()
}

pub(super) fn comparison_path(path: &Path) -> PathBuf {
    katalog_core::import::placement::comparison_path(path)
}

pub(super) fn reject_catalog_root_relocation(conn: &Connection, path: &Path) -> CmdResult<()> {
    let Some(base) = db::printer_link::get_setting(conn, SETTING_CATALOG_BASE_DIR)? else {
        return Ok(());
    };
    let base = resolve_path_for_sensitivity_check(Path::new(&base))?;
    let source = resolve_path_for_sensitivity_check(path)?;
    // Relocating an ancestor also invalidates the persisted import destination.
    if comparison_path(&base).starts_with(comparison_path(&source)) {
        return Err(CmdError::coded(ErrorCode::CatalogRootProtected));
    }
    Ok(())
}

// Pure component comparison; callers resolve existing filesystem paths first.
#[cfg(test)]
pub(super) fn find_catalog_parent(
    path: &Path,
    folders: &[db::models::FolderRecord],
) -> Option<i64> {
    katalog_core::folder_create::find_catalog_parent(path, folders)
}

/// The disk access of "rename/move folder" (core trait) on top of the desktop's `Fs` boundary:
/// every call goes to the same `Fs` method as before, so the sequence of calls (and the
/// injected faults of the tests) is unchanged.
struct FolderMoveFsAdapter<'a>(&'a dyn Fs);

impl katalog_core::file_rename::FileRenameFs for FolderMoveFsAdapter<'_> {
    fn symlink_metadata(&self, path: &Path) -> std::io::Result<std::fs::Metadata> {
        self.0.symlink_metadata(path)
    }
    fn read_dir_names(&self, dir: &Path) -> std::io::Result<Vec<std::ffi::OsString>> {
        self.0.read_dir_names(dir)
    }
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.0.canonicalize(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.0.rename(from, to)
    }
    fn move_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        move_file_with(self.0, from, to)
    }
}

impl katalog_core::folder_move::FolderMoveFs for FolderMoveFsAdapter<'_> {
    fn is_dir(&self, path: &Path) -> bool {
        self.0.is_dir(path)
    }
    fn exists(&self, path: &Path) -> bool {
        self.0.exists(path)
    }
}

/// Core logic of `rename_folder`, without `State`, so it's testable.
fn rename_folder_with_conn(
    conn: &Connection,
    id: i64,
    name: String,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<()> {
    rename_folder_with_conn_fs(&RealFs, conn, id, name, sensitive_dirs)
}

/// [`rename_folder_with_conn`] with the file system passed in (tests fail a step on purpose).
pub(super) fn rename_folder_with_conn_fs(
    fs: &dyn Fs,
    conn: &Connection,
    id: i64,
    name: String,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<()> {
    katalog_core::folder_move::rename_folder(
        conn,
        &FolderMoveFsAdapter(fs),
        id,
        name,
        sensitive_dirs,
    )
    .map_err(Into::into)
}
/// Renames a real folder on disk (`std::fs::rename`) and updates `folders.name`
/// plus, recursively, `folders.path`/`files.path` for the folder and all its
/// descendants.
#[tauri::command]
pub fn rename_folder(state: State<AppState>, folder_id: String, name: String) -> CmdResult<()> {
    let _catalog_share = state.import_jobs.gate.exclusive()?;
    let id: i64 = folder_id
        .parse()
        .map_err(|_| "invalid folder id".to_string())?;
    let conn = lock_db(&state)?;
    rename_folder_with_conn(&conn, id, name, &state.sensitive_dirs)
}
/// Core logic of `move_folder`, without `State`, so it's testable.
fn move_folder_with_conn(
    conn: &Connection,
    id: i64,
    target: Option<i64>,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<()> {
    move_folder_with_conn_fs(&RealFs, conn, id, target, sensitive_dirs)
}

/// [`move_folder_with_conn`] with the file system passed in (tests fail a step on purpose).
pub(super) fn move_folder_with_conn_fs(
    fs: &dyn Fs,
    conn: &Connection,
    id: i64,
    target: Option<i64>,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<()> {
    katalog_core::folder_move::move_folder(
        conn,
        &FolderMoveFsAdapter(fs),
        id,
        target,
        sensitive_dirs,
    )
    .map_err(Into::into)
}
/// Moves a folder on disk below another parent folder and updates `parent_id`
/// and all paths below. Rejects cycles and `new_parent_id: None`.
#[tauri::command]
pub fn move_folder(
    state: State<AppState>,
    folder_id: String,
    new_parent_id: Option<String>,
) -> CmdResult<()> {
    let _catalog_share = state.import_jobs.gate.exclusive()?;
    let id: i64 = folder_id
        .parse()
        .map_err(|_| "invalid folder id".to_string())?;
    let target: Option<i64> = new_parent_id
        .map(|s| {
            s.parse::<i64>()
                .map_err(|_| "invalid folder id".to_string())
        })
        .transpose()?;

    let conn = lock_db(&state)?;
    if let Some(target) = target {
        super::check_folder_root(&conn, target)?;
    }
    move_folder_with_conn(&conn, id, target, &state.sensitive_dirs)
}
// async because blocking_pick_folder() blocks until the dialog closes. The
// picked folder then counts as an allowed extraction target (`ApprovedTargets`).
#[tauri::command]
pub async fn pick_folder_path(
    app: tauri::AppHandle,
    approved: State<'_, ApprovedTargets>,
) -> CmdResult<Option<String>> {
    let picked = app.dialog().file().blocking_pick_folder();
    let path = picked.and_then(|p| p.into_path().ok());
    if let Some(path) = &path {
        approved.approve(path);
        use tauri::Manager;
        app.state::<AppState>().import_jobs.observe_picker(path);
    }
    Ok(path.map(|p| p.to_string_lossy().to_string()))
}
/// Core logic of `register_catalog_base_dir`, without `State`, so it's testable.
fn register_catalog_base_dir_with_conn(conn: &Connection, dir: &Path) -> CmdResult<FolderDto> {
    if !dir.exists() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }

    let id = db::ensure_folder_path(conn, dir, dir).map_err(|e| e.to_string())?;

    let folders = db::list_folders(conn).map_err(|e| e.to_string())?;
    let folder = folders
        .iter()
        .find(|f| f.id == id)
        .ok_or_else(|| "folder not found".to_string())?;

    Ok(FolderDto {
        id: folder.id.to_string(),
        name: folder.name.clone(),
        path: folder.path.clone(),
        parent_id: folder.parent_id.map(|p| p.to_string()),
        count: 0,
        missing: false,
        move_target: true,
    })
}
/// Only folders the user picked or created in the app may become the catalog
/// root: its folder row makes it an allowed extraction target
/// (`target_is_approved`), so an arbitrary path from the frontend would widen
/// that allowlist.
fn register_picked_catalog_base_dir(
    conn: &Connection,
    approved: &ApprovedTargets,
    sensitive_dirs: &[PathBuf],
    dir: &Path,
) -> CmdResult<FolderDto> {
    if !approved.contains(dir) {
        return Err("Der Ordner wurde nicht in der App ausgewählt".into());
    }
    reject_if_sensitive_path(dir, sensitive_dirs)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let folder = register_catalog_base_dir_with_conn(&tx, dir)?;
    db::printer_link::set_setting(&tx, SETTING_CATALOG_BASE_DIR, &folder.path)
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(folder)
}
/// Registers a picked base directory as the catalog root: creates it if needed
/// and idempotently ensures a `folders` row.
#[tauri::command]
pub fn register_catalog_base_dir(
    state: State<'_, AppState>,
    approved: State<'_, ApprovedTargets>,
    path: String,
) -> CmdResult<FolderDto> {
    let dir = std::path::PathBuf::from(&path);
    let conn = lock_db(&state)?;
    register_picked_catalog_base_dir(&conn, &approved, &state.sensitive_dirs, &dir)
}

/// Like `register_catalog_base_dir_with_conn`, but NEVER creates a directory:
/// at startup a storage location deleted in the meantime must not silently
/// reappear. `None` if the folder is missing.
pub(super) fn register_existing_catalog_base_dir_with_conn(
    conn: &Connection,
    dir: &Path,
    sensitive_dirs: &[PathBuf],
) -> CmdResult<Option<FolderDto>> {
    archives::check_managed_location(dir, &expand_sensitive_dirs(sensitive_dirs))?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let saved =
        db::printer_link::get_setting(&tx, SETTING_CATALOG_BASE_DIR).map_err(|e| e.to_string())?;
    if saved
        .as_deref()
        .is_some_and(|saved| saved != dir.to_string_lossy())
    {
        return Err(
            "Der Katalog-Speicherort stimmt nicht mit dem registrierten Pfad überein".into(),
        );
    }
    if !dir.is_dir() {
        return Ok(None);
    }
    // Startup must never create a directory, even if it disappears after is_dir.
    let id = db::ensure_folder_path(&tx, dir, dir).map_err(|e| e.to_string())?;
    let folder = db::list_folders(&tx)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|folder| folder.id == id)
        .ok_or_else(|| "folder not found".to_string())?;
    let folder = FolderDto {
        id: folder.id.to_string(),
        name: folder.name,
        path: folder.path,
        parent_id: folder.parent_id.map(|id| id.to_string()),
        count: 0,
        missing: false,
        move_target: true,
    };
    db::printer_link::set_setting(&tx, SETTING_CATALOG_BASE_DIR, &folder.path)
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some(folder))
}
/// Called at startup: makes sure a configured storage location has a folder row
/// (among other things so it counts as an extraction target, see
/// `target_is_approved`).
#[tauri::command]
pub fn register_existing_catalog_base_dir(
    state: State<AppState>,
    path: String,
) -> CmdResult<Option<FolderDto>> {
    let conn = lock_db(&state)?;
    register_existing_catalog_base_dir_with_conn(&conn, Path::new(&path), &state.sensitive_dirs)
}

// Name rules shared with the import worker (date prefix on import).
#[allow(unused_imports)]
pub(super) use katalog_core::import::file_names::WINDOWS_RESERVED_NAMES;
pub(super) use katalog_core::import::file_names::{FORBIDDEN_DIR_NAME_CHARS, MAX_DIR_NAME_BYTES};

/// Name of a new catalog folder, typed freely by the user. Must be exactly one
/// harmless path component, otherwise "../x" or "/etc/x" would create the folder
/// outside the chosen place (CWE-22). The frontend shows the same rules as a hint,
/// this check is the one that counts.
fn validate_new_catalog_dir_name(name: &str) -> CmdResult<()> {
    validate_dir_name(name, true)
}

pub(super) fn validate_dir_name(name: &str, limit_length: bool) -> CmdResult<()> {
    validate_name(name, limit_length, NameKind::Folder)
}

/// What a name is for. The messages differ in wording per kind, so the backend
/// picks a code per kind instead of passing the kind as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameKind {
    Folder,
    File,
}

pub(super) fn validate_name(name: &str, limit_length: bool, kind: NameKind) -> CmdResult<()> {
    let code = |folder: ErrorCode, file: ErrorCode| match kind {
        NameKind::Folder => folder,
        NameKind::File => file,
    };
    if name.trim().is_empty() {
        return Err(CmdError::coded(code(
            ErrorCode::FolderNameEmpty,
            ErrorCode::FileNameEmpty,
        )));
    }
    if let Some(c) = name
        .chars()
        .find(|c| FORBIDDEN_DIR_NAME_CHARS.contains(c) || c.is_control())
    {
        let shown = if c.is_control() {
            format!("U+{:04X}", c as u32)
        } else {
            c.to_string()
        };
        return Err(CmdError::coded_with(
            code(
                ErrorCode::FolderNameForbiddenChar,
                ErrorCode::FileNameForbiddenChar,
            ),
            [shown],
        ));
    }
    if limit_length && name.len() > MAX_DIR_NAME_BYTES {
        return Err(CmdError::coded(code(
            ErrorCode::FolderNameTooLong,
            ErrorCode::FileNameTooLong,
        )));
    }
    let not_allowed = || {
        CmdError::coded(code(
            ErrorCode::FolderNameNotAllowed,
            ErrorCode::FileNameNotAllowed,
        ))
    };
    if name == "." || name == ".." {
        return Err(not_allowed());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(CmdError::coded(code(
            ErrorCode::FolderNameEndsWithDotOrSpace,
            ErrorCode::FileNameEndsWithDotOrSpace,
        )));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem.as_str()) {
        return Err(CmdError::coded(code(
            ErrorCode::FolderNameWindowsReserved,
            ErrorCode::FileNameWindowsReserved,
        )));
    }
    // Defence in depth: whatever slipped through above must still be a single
    // plain component, never a root, prefix or parent reference.
    let mut components = Path::new(name).components();
    if !matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) {
        return Err(not_allowed());
    }
    Ok(())
}

/// Places suggested by the app itself (the Documents folder) that may receive a
/// new catalog folder. Kept apart from `ApprovedTargets`: that set is also the
/// archive extraction allowlist, and a suggestion the user never confirmed must
/// not widen it.
#[derive(Default)]
pub struct ApprovedCatalogParents(std::sync::Mutex<HashSet<PathBuf>>);

impl ApprovedCatalogParents {
    pub(crate) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn approve(&self, path: &Path) {
        if let Ok(mut set) = self.0.lock() {
            set.insert(path.to_path_buf());
        }
    }

    fn contains(&self, path: &Path) -> bool {
        self.0.lock().map(|set| set.contains(path)).unwrap_or(false)
    }
}

/// Full path of the new catalog folder. The parent must have come from the
/// backend (folder picker or the Documents suggestion): a compromised frontend
/// could otherwise create folders anywhere the user can write.
fn new_catalog_dir_target(
    picked: &ApprovedTargets,
    suggested: &ApprovedCatalogParents,
    parent: &Path,
    name: &str,
) -> CmdResult<PathBuf> {
    validate_new_catalog_dir_name(name)?;
    if !picked.contains(parent) && !suggested.contains(parent) {
        return Err("Der übergeordnete Ordner wurde nicht in der App ausgewählt".into());
    }
    Ok(parent.join(name))
}

/// What is already on disk under the chosen name.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CatalogDirState {
    New,
    ExistingDir,
    ExistingFile,
    /// A symlink or junction. Reusing it would register (and approve) whatever
    /// it points to, possibly far outside the chosen place.
    Link,
}

fn catalog_dir_state(parent: &Path, target: &Path) -> CmdResult<CatalogDirState> {
    let meta = match std::fs::symlink_metadata(target) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(CatalogDirState::New),
        Err(e) => return Err(map_catalog_dir_io_error(e)),
    };
    if meta.file_type().is_symlink() {
        return Ok(CatalogDirState::Link);
    }
    if !meta.is_dir() {
        return Ok(CatalogDirState::ExistingFile);
    }
    // Reparse points that aren't reported as symlinks still resolve elsewhere;
    // the resolved folder must stay inside the resolved parent.
    let parent_real = parent.canonicalize().map_err(map_catalog_dir_io_error)?;
    let target_real = target.canonicalize().map_err(map_catalog_dir_io_error)?;
    if !target_real.starts_with(&parent_real) {
        return Ok(CatalogDirState::Link);
    }
    Ok(CatalogDirState::ExistingDir)
}

/// Turns the OS errors a user can cause or fix (while inspecting or creating
/// the new folder) into expected errors with a clear message; everything else
/// stays a real fault.
fn map_catalog_dir_io_error(e: std::io::Error) -> CmdError {
    use std::io::ErrorKind;
    #[cfg(target_os = "linux")]
    const NAME_TOO_LONG: &[i32] = &[36];
    #[cfg(target_os = "macos")]
    const NAME_TOO_LONG: &[i32] = &[63];
    #[cfg(target_os = "windows")]
    const NAME_TOO_LONG: &[i32] = &[206];
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    const NAME_TOO_LONG: &[i32] = &[];

    let too_long = e
        .raw_os_error()
        .is_some_and(|code| NAME_TOO_LONG.contains(&code));
    match e.kind() {
        ErrorKind::PermissionDenied => CmdError::coded(ErrorCode::CatalogDirNoPermission),
        _ if too_long => CmdError::coded(ErrorCode::CatalogDirNameTooLong),
        ErrorKind::InvalidFilename => CmdError::coded(ErrorCode::CatalogDirNameInvalid),
        ErrorKind::AlreadyExists => CmdError::coded(ErrorCode::CatalogDirRaced),
        _ => e.to_string().into(),
    }
}

/// Creates the catalog folder, or reuses it if it already exists (the user may
/// simply retype the name of a folder they created by hand). The result counts
/// as picked in the app, like a folder from `pick_folder_path`.
fn create_catalog_dir_at(
    picked: &ApprovedTargets,
    suggested: &ApprovedCatalogParents,
    sensitive_dirs: &[PathBuf],
    parent: &Path,
    name: &str,
) -> CmdResult<PathBuf> {
    let target = new_catalog_dir_target(picked, suggested, parent, name)?;
    reject_if_sensitive_path(&target, sensitive_dirs)?;
    // The messages below are a fallback: the dialog asks `preview_catalog_dir`
    // first and shows its own translated hint for these states.
    match catalog_dir_state(parent, &target)? {
        CatalogDirState::ExistingDir => {
            log::info!(target: "setup", "Katalog-Ordner existiert bereits und wird verwendet");
        }
        CatalogDirState::ExistingFile => {
            return Err(CmdError::coded(ErrorCode::CatalogDirIsFile));
        }
        CatalogDirState::Link => {
            return Err(CmdError::coded(ErrorCode::CatalogDirIsLink));
        }
        CatalogDirState::New => {
            // create_dir, not create_dir_all: a parent deleted in the meantime must
            // not be recreated behind the user's back.
            std::fs::create_dir(&target).map_err(map_catalog_dir_io_error)?;
            log::info!(target: "setup", "Katalog-Ordner angelegt");
        }
    }
    picked.approve(&target);
    Ok(target)
}

/// Suggested place for a new catalog folder: the user's Documents folder, if
/// the system has one. Approved only as a parent for `create_catalog_dir`.
#[tauri::command]
pub fn default_catalog_parent(
    app: tauri::AppHandle,
    suggested: State<'_, ApprovedCatalogParents>,
) -> Option<String> {
    use tauri::Manager;
    let dir = app.path().document_dir().ok().filter(|d| d.is_dir())?;
    suggested.approve(&dir);
    Some(dir.to_string_lossy().into_owned())
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDirPreview {
    pub path: String,
    pub state: CatalogDirState,
}

/// Shows what `create_catalog_dir` would do, before anything happens on disk.
/// The path is joined here so it uses the separator of the running OS.
#[tauri::command]
pub fn preview_catalog_dir(
    picked: State<'_, ApprovedTargets>,
    suggested: State<'_, ApprovedCatalogParents>,
    parent: String,
    name: String,
) -> CmdResult<CatalogDirPreview> {
    let parent = Path::new(&parent);
    let target = new_catalog_dir_target(&picked, &suggested, parent, &name)?;
    let state = catalog_dir_state(parent, &target)?;
    Ok(CatalogDirPreview {
        path: target.to_string_lossy().into_owned(),
        state,
    })
}

/// Creates (or reuses) the folder `name` inside an approved `parent` and returns
/// its path; the caller then registers it with `register_catalog_base_dir`.
/// The OS folder picker can't always create folders (e.g. with GTK on Linux),
/// so the app does it itself.
#[tauri::command]
pub fn create_catalog_dir(
    state: State<'_, AppState>,
    picked: State<'_, ApprovedTargets>,
    suggested: State<'_, ApprovedCatalogParents>,
    parent: String,
    name: String,
) -> CmdResult<String> {
    create_catalog_dir_at(
        &picked,
        &suggested,
        &state.sensitive_dirs,
        Path::new(&parent),
        &name,
    )
    .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_root_and_ancestors_cannot_be_moved_or_renamed() {
        for ancestor in [false, true] {
            for rename in [false, true] {
                let dir = unique_test_dir("catalog_root_protection");
                let parent = dir.join("parent");
                let root = parent.join("catalog");
                let target = dir.join("target");
                std::fs::create_dir_all(&root).unwrap();
                std::fs::create_dir_all(&target).unwrap();
                let conn = db::connect_in_memory().unwrap();
                let source = if ancestor { &parent } else { &root };
                let id =
                    db::insert_folder_with_parent(&conn, "source", None, source.to_str().unwrap())
                        .unwrap();
                let target_id =
                    db::insert_folder_with_parent(&conn, "target", None, target.to_str().unwrap())
                        .unwrap();
                db::printer_link::set_setting(
                    &conn,
                    SETTING_CATALOG_BASE_DIR,
                    root.to_str().unwrap(),
                )
                .unwrap();
                let result = if rename {
                    rename_folder_with_conn(&conn, id, "renamed".into(), &[])
                } else {
                    move_folder_with_conn(&conn, id, Some(target_id), &[])
                };
                assert!(result.is_err(), "configured root must remain reachable");
                assert!(root.is_dir());
                assert_eq!(
                    db::list_folders(&conn)
                        .unwrap()
                        .iter()
                        .find(|f| f.id == id)
                        .unwrap()
                        .path,
                    source.to_str().unwrap()
                );
                assert_eq!(
                    db::printer_link::get_setting(&conn, SETTING_CATALOG_BASE_DIR)
                        .unwrap()
                        .as_deref(),
                    root.to_str()
                );
                std::fs::remove_dir_all(dir).unwrap();
            }
        }
    }

    #[test]
    fn move_folder_uses_disk_basename_instead_of_display_name() {
        let dir = unique_test_dir("move_folder_basename");
        let source = dir.join("actual");
        let target = dir.join("target");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        let conn = db::connect_in_memory().unwrap();
        let id =
            db::insert_folder_with_parent(&conn, "C:fake", None, source.to_str().unwrap()).unwrap();
        let target_id =
            db::insert_folder_with_parent(&conn, "target", None, target.to_str().unwrap()).unwrap();
        move_folder_with_conn(&conn, id, Some(target_id), &[]).unwrap();
        assert!(target.join("actual").is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn managed_folders_reject_ancestors_before_adoption_or_rename() {
        let dir = unique_test_dir("protected_ancestor");
        let sensitive = dir.join("private");
        std::fs::create_dir_all(&sensitive).unwrap();
        let conn = db::connect_in_memory().unwrap();
        assert!(register_existing_catalog_base_dir_with_conn(
            &conn,
            &dir,
            std::slice::from_ref(&sensitive)
        )
        .is_err());
        let id = db::insert_folder_with_parent(&conn, "root", None, dir.to_str().unwrap()).unwrap();
        assert!(rename_folder_with_conn(
            &conn,
            id,
            "renamed".into(),
            std::slice::from_ref(&sensitive)
        )
        .is_err());
        let target = unique_test_dir("protected_ancestor_target");
        std::fs::create_dir_all(&target).unwrap();
        let target_id =
            db::insert_folder_with_parent(&conn, "target", None, target.to_str().unwrap()).unwrap();
        assert!(move_folder_with_conn(&conn, id, Some(target_id), &[sensitive]).is_err());
        assert!(dir.exists());
        let _ = std::fs::remove_dir_all(target);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn folder_names_reject_windows_special_components_on_every_platform() {
        for name in [
            "D:Neu", "C:", "CON", "nul.txt", "COM1", "lpt9.log", "COM¹", "a.", "a ", "a?", "a*",
            "a|", "a\0",
        ] {
            assert!(validate_folder_name(name).is_err(), "accepted {name:?}");
        }
        for name in ["Neue Modelle", "COM10", "console", "Modell.stl"] {
            assert!(validate_folder_name(name).is_ok());
        }
    }

    #[test]
    fn create_folder_race_is_expected_but_other_io_errors_are_not() {
        let path = Path::new("/catalog/child");
        let err = map_create_folder_error(std::io::ErrorKind::AlreadyExists.into(), path);
        assert!(err.expected);
        assert!(
            err.is(ErrorCode::FolderExists, &[&path.display().to_string()]),
            "{err:?}"
        );
        assert!(
            !map_create_folder_error(std::io::ErrorKind::PermissionDenied.into(), path).expected
        );
    }

    #[test]
    fn create_folder_without_explicit_parent_infers_catalog_parent() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_inferred");
        let parent =
            db::insert_folder_with_parent(&conn, "base", None, &base.to_string_lossy()).unwrap();
        let picked = base.join("uncatalogued");
        std::fs::create_dir(&picked).unwrap();
        let dir = picked.join("child");
        let dto = create_folder_with_conn(&conn, None, "child".into(), &dir, &[]).unwrap();
        assert_eq!(dto.parent_id, Some(parent.to_string()));
        let folders = db::list_folders(&conn).unwrap();
        assert_eq!(
            folders
                .iter()
                .find(|f| f.id.to_string() == dto.id)
                .unwrap()
                .parent_id,
            Some(parent)
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn catalog_parent_uses_deepest_component_prefix() {
        let folders = vec![
            db::models::FolderRecord {
                id: 1,
                name: "foo".into(),
                parent_id: None,
                path: "/a/foo".into(),
            },
            db::models::FolderRecord {
                id: 2,
                name: "deep".into(),
                parent_id: Some(1),
                path: "/a/foo/deep".into(),
            },
        ];
        for (path, expected) in [
            ("/a/foo/child", Some(1)),
            ("/a/foo/deep/child", Some(2)),
            ("/a/foobar", None),
            ("/elsewhere", None),
            ("/a/foo", Some(1)),
        ] {
            assert_eq!(
                find_catalog_parent(Path::new(path), &folders),
                expected,
                "{path}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn catalog_parent_handles_windows_case_and_separators() {
        let folders = vec![db::models::FolderRecord {
            id: 1,
            name: "Models".into(),
            parent_id: None,
            path: r"C:\Users\Models".into(),
        }];
        assert_eq!(
            find_catalog_parent(Path::new("c:/users/MODELS/child"), &folders),
            Some(1)
        );
        assert_eq!(
            find_catalog_parent(Path::new("c:/users/MODELS-other"), &folders),
            None
        );
    }

    /// #198: picking (or creating) the folder of that name in the dialog must not nest it again.
    #[test]
    fn picked_folder_with_the_new_name_is_the_target_not_its_parent() {
        let base = Path::new("/k/Katalog");
        assert_eq!(target_in_picked(base, "Technik"), base.join("Technik"));
        assert_eq!(
            target_in_picked(&base.join("Technik"), "Technik"),
            base.join("Technik")
        );
        // An existing folder of that name is reported as existing; nothing is nested into it.
        let conn = db::connect_in_memory().unwrap();
        let picked = unique_test_dir("create_picked_same_name").join("Technik");
        std::fs::create_dir_all(&picked).unwrap();
        let target = target_in_picked(&picked, "Technik");
        let err = create_folder_with_conn(&conn, None, "Technik".into(), &target, &[]).unwrap_err();
        assert!(
            err.is(ErrorCode::FolderExists, &[&picked.display().to_string()]),
            "{err:?}"
        );
        assert!(!picked.join("Technik").exists());
        assert!(db::list_folders(&conn).unwrap().is_empty());
        std::fs::remove_dir_all(picked.parent().unwrap()).unwrap();
    }

    /// #198: on case-insensitive file systems (macOS, Windows) `technik` in picked `Technik` is
    /// the same folder; on case-sensitive ones (Linux) it is a different one.
    #[test]
    fn picked_folder_name_case_follows_file_system_sensitivity() {
        let picked = Path::new("/k/Katalog/Technik");
        assert_eq!(target_in_picked_with(picked, "technik", true), picked);
        assert_eq!(
            target_in_picked_with(picked, "technik", false),
            picked.join("technik")
        );
        assert_eq!(target_in_picked_with(picked, "Technik", false), picked);
        assert_eq!(target_in_picked_with(picked, "Technik", true), picked);
    }

    #[test]
    fn create_folder_existing_target_is_expected_and_not_registered() {
        let conn = db::connect_in_memory().unwrap();
        let dir = unique_test_dir("create_existing");
        let err = create_folder_with_conn(&conn, None, "existing".into(), &dir, &[]).unwrap_err();
        assert!(err.expected, "{err}");
        assert!(
            err.is(ErrorCode::FolderExists, &[&dir.display().to_string()]),
            "{err:?}"
        );
        assert!(db::list_folders(&conn).unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn create_folder_new_target_returns_and_stores_parent() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_new");
        let parent =
            db::insert_folder_with_parent(&conn, "base", None, &base.to_string_lossy()).unwrap();
        let dir = base.join("child");
        let dto = create_folder_with_conn(&conn, Some(parent), "child".into(), &dir, &[]).unwrap();
        assert!(dir.is_dir());
        assert_eq!(dto.parent_id, Some(parent.to_string()));
        let folders = db::list_folders(&conn).unwrap();
        let stored = folders.iter().find(|f| f.id.to_string() == dto.id).unwrap();
        assert_eq!(stored.parent_id, Some(parent));
        assert_eq!(stored.path, dto.path);
        std::fs::remove_dir_all(base).unwrap();
    }

    fn rows(conn: &Connection) -> Vec<(i64, String, Option<i64>, String)> {
        let mut rows: Vec<_> = db::list_folders(conn)
            .unwrap()
            .into_iter()
            .map(|f| (f.id, f.name, f.parent_id, f.path))
            .collect();
        rows.sort_by_key(|r| r.0);
        rows
    }

    #[test]
    fn create_folder_parity_name_rules_map_to_codes() {
        let cases: &[(&str, ErrorCode, &[&str])] = &[
            ("", ErrorCode::FolderNameEmpty, &[]),
            ("   ", ErrorCode::FolderNameEmpty, &[]),
            ("a/b", ErrorCode::FolderNameForbiddenChar, &["/"]),
            ("a\0b", ErrorCode::FolderNameForbiddenChar, &["U+0000"]),
            ("D:Neu", ErrorCode::FolderNameForbiddenChar, &[":"]),
            (".", ErrorCode::FolderNameNotAllowed, &[]),
            ("..", ErrorCode::FolderNameNotAllowed, &[]),
            ("a.", ErrorCode::FolderNameEndsWithDotOrSpace, &[]),
            ("a ", ErrorCode::FolderNameEndsWithDotOrSpace, &[]),
            ("CON", ErrorCode::FolderNameWindowsReserved, &[]),
            ("nul.txt", ErrorCode::FolderNameWindowsReserved, &[]),
            ("lpt9.log", ErrorCode::FolderNameWindowsReserved, &[]),
        ];
        for (name, code, params) in cases {
            let err = validate_folder_name(name).unwrap_err();
            assert!(err.is(*code, params), "{name:?}: {err:?}");
        }
        let long = "a".repeat(MAX_DIR_NAME_BYTES + 1);
        assert!(validate_folder_name(&long)
            .unwrap_err()
            .is(ErrorCode::FolderNameTooLong, &[]));
        assert!(validate_folder_name(&"a".repeat(MAX_DIR_NAME_BYTES)).is_ok());
    }

    #[test]
    fn create_folder_parity_dto_rows_and_disk() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_dto");
        let parent =
            db::insert_folder_with_parent(&conn, "base", None, &base.to_string_lossy()).unwrap();
        let dir = base.join("Neu");
        let dto = create_folder_with_conn(&conn, Some(parent), "Neu".into(), &dir, &[]).unwrap();
        assert!(dir.is_dir());
        assert_eq!(dto.name, "Neu");
        assert_eq!(dto.path, dir.to_string_lossy());
        assert_eq!((dto.count, dto.missing, dto.move_target), (0, false, true));
        assert_eq!(dto.parent_id, Some(parent.to_string()));
        assert_eq!(
            rows(&conn),
            vec![
                (
                    parent,
                    "base".into(),
                    None,
                    base.to_string_lossy().into_owned()
                ),
                (
                    dto.id.parse().unwrap(),
                    "Neu".into(),
                    Some(parent),
                    dir.to_string_lossy().into_owned()
                ),
            ]
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn create_folder_parity_without_catalog_parent_stores_root() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_root");
        let dir = base.join("x");
        let dto = create_folder_with_conn(&conn, None, "x".into(), &dir, &[]).unwrap();
        assert_eq!(dto.parent_id, None);
        assert_eq!(rows(&conn).len(), 1);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn create_folder_parity_missing_parent_on_disk_is_plain_io_error() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_noparent");
        let dir = base.join("gone").join("child");
        let err = create_folder_with_conn(&conn, None, "child".into(), &dir, &[]).unwrap_err();
        assert!(!err.expected, "{err:?}");
        assert_eq!(
            err.message,
            std::fs::create_dir(&dir).unwrap_err().to_string()
        );
        assert!(rows(&conn).is_empty());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn create_folder_parity_sensitive_path_refused_before_disk() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_sensitive");
        let dir = base.join("child");
        let expected = reject_if_sensitive_path(&dir, std::slice::from_ref(&base)).unwrap_err();
        let err = create_folder_with_conn(
            &conn,
            None,
            "child".into(),
            &dir,
            std::slice::from_ref(&base),
        )
        .unwrap_err();
        assert_eq!(
            (err.expected, &err.message, &err.params),
            (expected.expected, &expected.message, &expected.params)
        );
        assert!(!dir.exists());
        assert!(rows(&conn).is_empty());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn create_folder_parity_permission_denied_is_unexpected_and_unregistered() {
        use std::os::unix::fs::PermissionsExt;
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_perm");
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o555)).unwrap();
        let dir = base.join("child");
        let can_write = std::fs::create_dir(base.join("probe")).is_ok();
        let result = create_folder_with_conn(&conn, None, "child".into(), &dir, &[]);
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
        if !can_write {
            let err = result.unwrap_err();
            assert!(!err.expected, "{err:?}");
            assert!(!dir.exists());
            assert!(rows(&conn).is_empty());
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn create_folder_parity_existing_file_is_folder_exists() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_file");
        let dir = base.join("f");
        std::fs::write(&dir, b"x").unwrap();
        let err = create_folder_with_conn(&conn, None, "f".into(), &dir, &[]).unwrap_err();
        assert!(
            err.is(ErrorCode::FolderExists, &[&dir.display().to_string()]),
            "{err:?}"
        );
        assert!(dir.is_file());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn create_folder_fault_mkdir_error_maps_and_leaves_no_row() {
        use super::super::fs_boundary::{FaultFs, Op};
        use std::io::ErrorKind::{AlreadyExists, PermissionDenied};
        for (kind, coded) in [(PermissionDenied, false), (AlreadyExists, true)] {
            let conn = db::connect_in_memory().unwrap();
            let base = unique_test_dir("create_fault_mkdir");
            let dir = base.join("child");
            let fs = FaultFs::new().fail(Op::CreateDir, 1, kind);
            let err = create_folder_with_conn_fs(&conn, &fs, None, "child".into(), &dir, &[])
                .unwrap_err();
            if coded {
                assert!(
                    err.is(ErrorCode::FolderExists, &[&dir.display().to_string()]),
                    "{err:?}"
                );
            } else {
                assert!(!err.expected, "{err:?}");
                assert!(err.message.contains("CreateDir"), "{err:?}");
            }
            assert!(!dir.exists());
            assert!(rows(&conn).is_empty());
            std::fs::remove_dir_all(base).unwrap();
        }
    }

    #[test]
    fn create_folder_fault_case_insensitive_sibling_is_folder_exists_before_mkdir() {
        use super::super::fs_boundary::{FaultFs, Op};
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_fault_case");
        std::fs::create_dir(base.join("Neu")).unwrap();
        let dir = base.join("neu");
        let fs = FaultFs::new().case_insensitive();
        let err = create_folder_with_conn_fs(&conn, &fs, None, "neu".into(), &dir, &[]);
        let ci_hit = err
            .as_ref()
            .err()
            .is_some_and(|e| e.is(ErrorCode::FolderExists, &[&dir.display().to_string()]));
        // On a case-sensitive disk the lookalike is a different folder; both outcomes are consistent.
        assert!(ci_hit || dir.is_dir(), "{err:?}");
        assert_eq!(fs.count(Op::CreateDir) == 0, ci_hit);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn create_folder_parity_parent_lookup() {
        let conn = db::connect_in_memory().unwrap();
        let base = unique_test_dir("create_parity_lookup");
        let parent =
            db::insert_folder_with_parent(&conn, "base", None, &base.to_string_lossy()).unwrap();
        assert_eq!(
            new_dir_below_parent(&conn, parent, "n").unwrap(),
            base.join("n")
        );
        assert_eq!(
            new_dir_below_parent(&conn, parent + 99, "n")
                .unwrap_err()
                .message,
            "folder not found"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn startup_registration_remembers_first_path_and_accepts_saved_path() {
        let conn = db::connect_in_memory().unwrap();
        let dir = unique_test_dir("startup_first_path");
        let first = register_existing_catalog_base_dir_with_conn(&conn, &dir, &[])
            .unwrap()
            .unwrap();
        assert_eq!(
            db::printer_link::get_setting(&conn, "catalog_base_dir").unwrap(),
            Some(first.path.clone())
        );
        let second = register_existing_catalog_base_dir_with_conn(&conn, &dir, &[])
            .unwrap()
            .unwrap();
        assert_eq!(first.id, second.id);
    }

    #[test]
    fn startup_registration_rejects_different_saved_path_even_with_existing_row() {
        let conn = db::connect_in_memory().unwrap();
        let dir = unique_test_dir("startup_wrong_path");
        db::printer_link::set_setting(&conn, "catalog_base_dir", "/saved/catalog").unwrap();
        assert!(register_existing_catalog_base_dir_with_conn(&conn, &dir, &[]).is_err());
        assert!(db::list_folders(&conn).unwrap().is_empty());
        db::ensure_folder_path(&conn, &dir, &dir).unwrap();
        assert!(register_existing_catalog_base_dir_with_conn(&conn, &dir, &[]).is_err());
        assert_eq!(
            db::printer_link::get_setting(&conn, "catalog_base_dir")
                .unwrap()
                .as_deref(),
            Some("/saved/catalog")
        );
    }

    #[test]
    fn startup_registration_rejects_sensitive_path_before_first_adoption() {
        let conn = db::connect_in_memory().unwrap();
        let dir = unique_test_dir("startup_sensitive_path");
        assert!(register_existing_catalog_base_dir_with_conn(
            &conn,
            &dir,
            std::slice::from_ref(&dir)
        )
        .is_err());
        assert!(db::list_folders(&conn).unwrap().is_empty());
        assert_eq!(
            db::printer_link::get_setting(&conn, "catalog_base_dir").unwrap(),
            None
        );
        db::ensure_folder_path(&conn, &dir, &dir).unwrap();
        db::printer_link::set_setting(&conn, "catalog_base_dir", &dir.to_string_lossy()).unwrap();
        assert!(register_existing_catalog_base_dir_with_conn(
            &conn,
            &dir,
            std::slice::from_ref(&dir)
        )
        .is_err());
    }

    #[test]
    fn picked_registration_overwrites_saved_path() {
        let conn = db::connect_in_memory().unwrap();
        let dir = unique_test_dir("picked_replaces_saved_path");
        db::printer_link::set_setting(&conn, "catalog_base_dir", "/old/catalog").unwrap();
        let approved = ApprovedTargets::default();
        approved.approve(&dir);
        let folder = register_picked_catalog_base_dir(&conn, &approved, &[], &dir).unwrap();
        assert_eq!(
            db::printer_link::get_setting(&conn, "catalog_base_dir").unwrap(),
            Some(folder.path)
        );
    }

    #[test]
    fn startup_registration_of_the_base_dir_never_creates_a_missing_directory() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let missing = unique_test_dir("register-existing-missing");
        std::fs::remove_dir_all(&missing).unwrap();
        assert!(
            register_existing_catalog_base_dir_with_conn(&conn, &missing, &[])
                .unwrap()
                .is_none()
        );
        assert!(!missing.exists(), "Startaufruf darf keinen Ordner anlegen");

        let existing = unique_test_dir("register-existing-present");
        let first = register_existing_catalog_base_dir_with_conn(&conn, &existing, &[])
            .unwrap()
            .unwrap();
        let second = register_existing_catalog_base_dir_with_conn(&conn, &existing, &[])
            .unwrap()
            .unwrap();
        assert_eq!(first.id, second.id, "idempotent");
        assert_eq!(first.path, existing.to_string_lossy());
    }

    #[test]
    fn register_catalog_base_dir_creates_missing_directory_and_is_idempotent() {
        // Picked in the app, then deleted before registering: the folder is
        // recreated. Only the unique path is used.
        let base = unique_test_dir("register-base-dir");
        let approved = ApprovedTargets::default();
        approved.approve(&base);
        std::fs::remove_dir_all(&base).expect("remove freshly created test dir");
        assert!(!base.exists());

        let conn = crate::db::connect_in_memory().expect("connect");

        let first = register_picked_catalog_base_dir(&conn, &approved, &[], &base)
            .expect("first call should succeed");
        assert!(base.exists(), "directory must be created on disk");
        assert_eq!(first.name, base.file_name().unwrap().to_string_lossy());
        assert_eq!(first.parent_id, None);

        let second = register_picked_catalog_base_dir(&conn, &approved, &[], &base)
            .expect("second call should succeed");
        assert_eq!(
            first.id, second.id,
            "same path must resolve to the same folder id"
        );

        assert_eq!(
            db::list_folders(&conn).unwrap().len(),
            1,
            "must not create a duplicate folders row"
        );

        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn move_folder_rejects_moving_into_own_descendant() {
        let tmp = unique_test_dir("move_folder_cycle");
        let a_dir = tmp.join("A");
        let b_dir = a_dir.join("B");
        std::fs::create_dir_all(&b_dir).unwrap();

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");
        let b_id = db::insert_folder_with_parent(&conn, "B", Some(a_id), &b_dir.to_string_lossy())
            .expect("insert B");

        let result = move_folder_with_conn(&conn, a_id, Some(b_id), &[]);
        assert!(
            result.is_err(),
            "moving A into its own descendant B must be rejected"
        );

        // Neither disk nor DB may have changed.
        assert!(a_dir.exists());
        assert!(b_dir.exists());
        let folders = db::list_folders(&conn).expect("list_folders");
        let a_after = folders
            .iter()
            .find(|f| f.id == a_id)
            .expect("A still present");
        assert_eq!(
            a_after.parent_id, None,
            "A's parent_id must be unchanged after rejected move"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    fn two_folders(name: &str) -> (PathBuf, Connection, i64, i64, PathBuf, PathBuf) {
        let tmp = unique_test_dir(name);
        let a_dir = tmp.join("A");
        let b_dir = tmp.join("B");
        std::fs::create_dir_all(&a_dir).unwrap();
        std::fs::create_dir_all(&b_dir).unwrap();
        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id =
            db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy()).unwrap();
        let b_id =
            db::insert_folder_with_parent(&conn, "B", None, &b_dir.to_string_lossy()).unwrap();
        (tmp, conn, a_id, b_id, a_dir, b_dir)
    }
    fn expected_refusal(result: CmdResult<()>) -> CmdError {
        let err = result.expect_err("move must be refused");
        assert!(
            err.expected,
            "refusals are feedback, not faults: {}",
            err.message
        );
        err
    }
    #[test]
    fn move_folder_explains_moving_into_itself() {
        let (tmp, conn, a_id, _, a_dir, _) = two_folders("move_folder_self");
        let refusal = expected_refusal(move_folder_with_conn(&conn, a_id, Some(a_id), &[]));
        assert!(
            refusal.is(ErrorCode::FolderMoveIntoSelf, &[]),
            "{refusal:?}"
        );
        assert!(a_dir.is_dir());
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_explains_a_target_that_already_has_the_name() {
        let (tmp, conn, a_id, b_id, a_dir, b_dir) = two_folders("move_folder_name_taken");
        std::fs::create_dir_all(b_dir.join("A")).unwrap();
        let refusal = expected_refusal(move_folder_with_conn(&conn, a_id, Some(b_id), &[]));
        assert!(
            refusal.is(
                ErrorCode::FolderMoveNameTaken,
                &[&b_dir.join("A").display().to_string()]
            ),
            "{refusal:?}"
        );
        assert!(a_dir.is_dir());
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_explains_a_target_that_is_the_current_parent() {
        let tmp = unique_test_dir("move_folder_already_there");
        let a_dir = tmp.join("A");
        let child = a_dir.join("child");
        std::fs::create_dir_all(&child).unwrap();
        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id =
            db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy()).unwrap();
        let child_id =
            db::insert_folder_with_parent(&conn, "child", Some(a_id), &child.to_string_lossy())
                .unwrap();
        let refusal = expected_refusal(move_folder_with_conn(&conn, child_id, Some(a_id), &[]));
        assert!(
            refusal.is(ErrorCode::FolderMoveAlreadyThere, &[]),
            "{refusal:?}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_checks_real_locations_for_a_stale_parent_link() {
        // The catalog lists B as a sibling of A, but B really lies inside A.
        let tmp = unique_test_dir("move_folder_stale_nesting");
        let a_dir = tmp.join("A");
        let b_dir = a_dir.join("B");
        std::fs::create_dir_all(&b_dir).unwrap();
        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id =
            db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy()).unwrap();
        let b_id =
            db::insert_folder_with_parent(&conn, "B", None, &b_dir.to_string_lossy()).unwrap();
        let refusal = expected_refusal(move_folder_with_conn(&conn, a_id, Some(b_id), &[]));
        assert!(
            refusal.is(ErrorCode::FolderMoveIntoSelfOrDescendant, &[]),
            "{refusal:?}"
        );
        assert!(a_dir.is_dir() && b_dir.is_dir());
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_explains_a_target_missing_on_disk() {
        let (tmp, conn, a_id, b_id, a_dir, b_dir) = two_folders("move_folder_missing_target");
        std::fs::remove_dir_all(&b_dir).unwrap();
        let refusal = expected_refusal(move_folder_with_conn(&conn, a_id, Some(b_id), &[]));
        assert!(
            refusal.is(
                ErrorCode::TargetFolderMissingOnDisk,
                &[&b_dir.display().to_string()]
            ),
            "{refusal:?}"
        );
        assert!(a_dir.is_dir());
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_explains_a_source_missing_on_disk() {
        let (tmp, conn, a_id, b_id, a_dir, _) = two_folders("move_folder_missing_source");
        std::fs::remove_dir_all(&a_dir).unwrap();
        let refusal = expected_refusal(move_folder_with_conn(&conn, a_id, Some(b_id), &[]));
        assert!(
            refusal.is(
                ErrorCode::FolderMissingOnDisk,
                &[&a_dir.display().to_string()]
            ),
            "{refusal:?}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_still_moves_into_a_valid_target() {
        let (tmp, conn, a_id, b_id, a_dir, b_dir) = two_folders("move_folder_valid");
        move_folder_with_conn(&conn, a_id, Some(b_id), &[]).unwrap();
        assert!(!a_dir.exists() && b_dir.join("A").is_dir());
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_rejects_none_target() {
        // move_folder(id, None) must be rejected (see move_folder_with_conn).
        let tmp = unique_test_dir("move_folder_none_target");
        let a_dir = tmp.join("A");
        let b_dir = a_dir.join("B");
        std::fs::create_dir_all(&b_dir).unwrap();

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");
        let b_id = db::insert_folder_with_parent(&conn, "B", Some(a_id), &b_dir.to_string_lossy())
            .expect("insert B");

        let result = move_folder_with_conn(&conn, b_id, None, &[]);
        assert!(
            result.is_err(),
            "move_folder with new_parent_id=None must be rejected"
        );

        assert!(b_dir.exists(), "B must remain at its old physical location");
        let folders = db::list_folders(&conn).expect("list_folders");
        let b_after = folders
            .iter()
            .find(|f| f.id == b_id)
            .expect("B still present");
        assert_eq!(
            b_after.parent_id,
            Some(a_id),
            "B's parent_id must be unchanged after rejected move"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn folder_operations_explain_invalid_names() {
        let conn = db::connect_in_memory().unwrap();
        for (name, code, params) in [
            (
                "Projekt: Test",
                ErrorCode::FolderNameForbiddenChar,
                vec![":"],
            ),
            ("Neu.", ErrorCode::FolderNameEndsWithDotOrSpace, vec![]),
            ("a?", ErrorCode::FolderNameForbiddenChar, vec!["?"]),
            ("CON", ErrorCode::FolderNameWindowsReserved, vec![]),
            ("", ErrorCode::FolderNameEmpty, vec![]),
            ("..", ErrorCode::FolderNameNotAllowed, vec![]),
        ] {
            assert!(
                validate_folder_name(name).unwrap_err().is(code, &params),
                "{name:?}"
            );
            assert!(
                rename_folder_with_conn(&conn, 0, name.into(), &[])
                    .unwrap_err()
                    .is(code, &params),
                "{name:?}"
            );
        }
        // A control character is reported by code point, never as the raw character.
        assert!(validate_folder_name("a\u{7}b")
            .unwrap_err()
            .is(ErrorCode::FolderNameForbiddenChar, &["U+0007"]));
        assert!(validate_folder_name("Projekt 2026").is_ok());
        assert!(validate_folder_name(&"a".repeat(256)).is_err());
        assert!(validate_new_catalog_dir_name(&"a".repeat(256)).is_err());
    }

    #[test]
    fn validate_folder_name_rejects_path_traversal_and_separators() {
        // create_folder/rename_folder must never use `name` unchecked (CWE-22).
        assert!(validate_folder_name("../etc").is_err());
        assert!(validate_folder_name("../../tmp/evil").is_err());
        assert!(validate_folder_name("a/b").is_err());
        assert!(validate_folder_name("a\\b").is_err());
        assert!(validate_folder_name("/etc").is_err());
        assert!(validate_folder_name("..").is_err());
        assert!(validate_folder_name(".").is_err());
        assert!(validate_folder_name("").is_err());
        assert!(validate_folder_name("   ").is_err());

        assert!(validate_folder_name("Tabletop").is_ok());
        assert!(validate_folder_name("Ersatzteile 2026").is_ok());
    }
    #[test]
    fn rename_folder_with_conn_rejects_sensitive_target_path() {
        let tmp = unique_test_dir("rename_folder_sensitive");
        let a_dir = tmp.join("A");
        std::fs::create_dir_all(&a_dir).unwrap();
        let sensitive = vec![tmp.clone()];

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");

        let result = rename_folder_with_conn(&conn, a_id, "B".to_string(), &sensitive);
        assert!(
            result.is_err(),
            "rename_folder_with_conn must reject a target path under a sensitive directory"
        );
        assert!(
            a_dir.exists(),
            "original directory must be untouched after a rejected rename"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_with_conn_rejects_sensitive_target_path() {
        let tmp = unique_test_dir("move_folder_sensitive");
        let a_dir = tmp.join("A");
        let b_dir = tmp.join("B");
        std::fs::create_dir_all(&a_dir).unwrap();
        std::fs::create_dir_all(&b_dir).unwrap();
        let sensitive = vec![tmp.clone()];

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");
        let b_id = db::insert_folder_with_parent(&conn, "B", None, &b_dir.to_string_lossy())
            .expect("insert B");

        let result = move_folder_with_conn(&conn, a_id, Some(b_id), &sensitive);
        assert!(
            result.is_err(),
            "move_folder_with_conn must reject a move into a sensitive directory"
        );
        assert!(
            a_dir.exists(),
            "original directory must be untouched after a rejected move"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn rename_folder_with_conn_rejects_name_with_path_traversal() {
        let tmp = unique_test_dir("rename_folder_traversal");
        let a_dir = tmp.join("A");
        std::fs::create_dir_all(&a_dir).unwrap();

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");

        let result = rename_folder_with_conn(&conn, a_id, "../../escaped".to_string(), &[]);
        assert!(
            result.is_err(),
            "rename_folder_with_conn must reject a name containing path separators"
        );

        assert!(
            a_dir.exists(),
            "original directory must be untouched after a rejected rename"
        );
        let folders = db::list_folders(&conn).expect("list_folders");
        let a_after = folders
            .iter()
            .find(|f| f.id == a_id)
            .expect("A still present");
        assert_eq!(
            a_after.name, "A",
            "name in the DB must be unchanged after a rejected rename"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn move_folder_updates_all_descendant_paths() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        fn write_minimal_3mf(path: &std::path::Path) {
            let mut buf = Vec::new();
            {
                let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
                let options = SimpleFileOptions::default();
                zip.start_file("[Content_Types].xml", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#).unwrap();
                zip.start_file("_rels/.rels", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/></Relationships>"#).unwrap();
                zip.start_file("3D/3dmodel.model", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources></resources><build></build></model>"#).unwrap();
                zip.finish().unwrap();
            }
            std::fs::write(path, &buf).expect("write temp file");
        }

        // Three levels, so a recursion bug in update_paths_under_folder shows up.
        let tmp = unique_test_dir("move_folder_descendants");
        let a_dir = tmp.join("A");
        let b_dir = a_dir.join("B");
        let c_dir = b_dir.join("C");
        let x_dir = tmp.join("X");
        std::fs::create_dir_all(&c_dir).unwrap();
        std::fs::create_dir_all(&x_dir).unwrap();
        let file_path = c_dir.join("model.3mf");
        write_minimal_3mf(&file_path);

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");
        let b_id = db::insert_folder_with_parent(&conn, "B", Some(a_id), &b_dir.to_string_lossy())
            .expect("insert B");
        let c_id = db::insert_folder_with_parent(&conn, "C", Some(b_id), &c_dir.to_string_lossy())
            .expect("insert C");
        let x_id = db::insert_folder_with_parent(&conn, "X", None, &x_dir.to_string_lossy())
            .expect("insert X");

        let imported =
            import_one(&conn, &file_path, None, None, Some(c_id)).expect("import should succeed");
        let file_id: i64 = imported.id.parse().unwrap();

        move_folder_with_conn(&conn, b_id, Some(x_id), &[]).expect("move should succeed");

        let expected_b_dir = x_dir.join("B");
        let expected_c_dir = expected_b_dir.join("C");
        let expected_file_path = expected_c_dir.join("model.3mf");

        assert!(
            expected_b_dir.exists(),
            "B must physically exist under X after move"
        );
        assert!(
            expected_c_dir.exists(),
            "C must physically exist under the new B location"
        );
        assert!(
            expected_file_path.exists(),
            "file must physically exist under the new C location"
        );
        assert!(
            !a_dir.join("B").exists(),
            "B must no longer exist under its old parent A"
        );

        let folders = db::list_folders(&conn).expect("list_folders");
        let b_after = folders.iter().find(|f| f.id == b_id).expect("B present");
        assert_eq!(b_after.parent_id, Some(x_id), "B's parent_id must now be X");
        assert_eq!(b_after.path, expected_b_dir.to_string_lossy().to_string());

        let c_after = folders.iter().find(|f| f.id == c_id).expect("C present");
        assert_eq!(
            c_after.path,
            expected_c_dir.to_string_lossy().to_string(),
            "C's path must carry the new B prefix"
        );

        let file_after = db::get_file(&conn, file_id)
            .expect("get_file")
            .expect("file exists");
        assert_eq!(
            file_after.path,
            expected_file_path.to_string_lossy().to_string(),
            "file path must carry the new B/C prefix"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn rename_folder_updates_own_and_descendant_paths() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        fn write_minimal_3mf(path: &std::path::Path) {
            let mut buf = Vec::new();
            {
                let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
                let options = SimpleFileOptions::default();
                zip.start_file("[Content_Types].xml", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#).unwrap();
                zip.start_file("_rels/.rels", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/></Relationships>"#).unwrap();
                zip.start_file("3D/3dmodel.model", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources></resources><build></build></model>"#).unwrap();
                zip.finish().unwrap();
            }
            std::fs::write(path, &buf).expect("write temp file");
        }

        // Three levels: B, C and the file must all follow.
        let tmp = unique_test_dir("rename_folder_descendants");
        let a_dir = tmp.join("A");
        let b_dir = a_dir.join("B");
        let c_dir = b_dir.join("C");
        std::fs::create_dir_all(&c_dir).unwrap();
        let file_path = c_dir.join("model.3mf");
        write_minimal_3mf(&file_path);

        let conn = crate::db::connect_in_memory().expect("connect");
        let a_id = db::insert_folder_with_parent(&conn, "A", None, &a_dir.to_string_lossy())
            .expect("insert A");
        let b_id = db::insert_folder_with_parent(&conn, "B", Some(a_id), &b_dir.to_string_lossy())
            .expect("insert B");
        let c_id = db::insert_folder_with_parent(&conn, "C", Some(b_id), &c_dir.to_string_lossy())
            .expect("insert C");

        let imported =
            import_one(&conn, &file_path, None, None, Some(c_id)).expect("import should succeed");
        let file_id: i64 = imported.id.parse().unwrap();

        rename_folder_with_conn(&conn, b_id, "B2".to_string(), &[]).expect("rename should succeed");

        let expected_b_dir = a_dir.join("B2");
        let expected_c_dir = expected_b_dir.join("C");
        let expected_file_path = expected_c_dir.join("model.3mf");

        assert!(expected_b_dir.exists(), "B2 must physically exist");
        assert!(
            expected_c_dir.exists(),
            "C must physically exist under the renamed B2"
        );
        assert!(
            expected_file_path.exists(),
            "file must physically exist under the renamed B2/C"
        );
        assert!(!b_dir.exists(), "old B directory must no longer exist");

        let folders = db::list_folders(&conn).expect("list_folders");
        let b_after = folders.iter().find(|f| f.id == b_id).expect("B present");
        assert_eq!(b_after.name, "B2");
        assert_eq!(b_after.path, expected_b_dir.to_string_lossy().to_string());

        let c_after = folders.iter().find(|f| f.id == c_id).expect("C present");
        assert_eq!(
            c_after.path,
            expected_c_dir.to_string_lossy().to_string(),
            "C's path must carry the new B2 prefix"
        );

        let file_after = db::get_file(&conn, file_id)
            .expect("get_file")
            .expect("file exists");
        assert_eq!(
            file_after.path,
            expected_file_path.to_string_lossy().to_string(),
            "file path must carry the new B2/C prefix"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn rename_folder_with_non_ascii_name_produces_correct_child_paths() {
        // substr() counts characters, not bytes: with a non-ASCII character a byte
        // offset would swallow the separator ("Neumodel.3mf").
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        fn write_minimal_3mf(path: &std::path::Path) {
            let mut buf = Vec::new();
            {
                let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
                let options = SimpleFileOptions::default();
                zip.start_file("[Content_Types].xml", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#).unwrap();
                zip.start_file("_rels/.rels", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/></Relationships>"#).unwrap();
                zip.start_file("3D/3dmodel.model", options).unwrap();
                zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources></resources><build></build></model>"#).unwrap();
                zip.finish().unwrap();
            }
            std::fs::write(path, &buf).expect("write temp file");
        }

        let tmp = unique_test_dir("rename_folder_non_ascii");
        let src_dir = tmp.join("Pr\u{fc}fen");
        std::fs::create_dir_all(&src_dir).unwrap();
        let file_path = src_dir.join("model.3mf");
        write_minimal_3mf(&file_path);

        let conn = crate::db::connect_in_memory().expect("connect");
        let folder_id =
            db::insert_folder_with_parent(&conn, "Pr\u{fc}fen", None, &src_dir.to_string_lossy())
                .expect("insert folder");

        let imported = import_one(&conn, &file_path, None, None, Some(folder_id))
            .expect("import should succeed");
        let file_id: i64 = imported.id.parse().unwrap();

        rename_folder_with_conn(&conn, folder_id, "Neu".to_string(), &[])
            .expect("rename should succeed");

        let expected_dir = tmp.join("Neu");
        let expected_file_path = expected_dir.join("model.3mf");

        assert!(
            expected_dir.exists(),
            "renamed folder must physically exist"
        );
        assert!(
            expected_file_path.exists(),
            "file must physically exist under the renamed folder"
        );

        let file_after = db::get_file(&conn, file_id)
            .expect("get_file")
            .expect("file exists");
        assert_eq!(
            file_after.path,
            expected_file_path.to_string_lossy().to_string(),
            "file path must be exactly '.../Neu/model.3mf', not corrupted by a byte-vs-character substr offset"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn case_only_folder_rename_and_db_failure_restore_exact_spelling() {
        for (old_name, new_name) in [("Models", "models"), ("models", "Models")] {
            for fail_db in [false, true] {
                let dir = unique_test_dir("case_only_folder");
                let old = dir.join(old_name);
                let new = dir.join(new_name);
                std::fs::create_dir(&old).unwrap();
                let child = old.join("part.stl");
                std::fs::write(&child, b"original").unwrap();
                let conn = db::connect_in_memory().unwrap();
                let id =
                    db::insert_folder_with_parent(&conn, old_name, None, &old.to_string_lossy())
                        .unwrap();
                let file_id =
                    db::test_insert_minimal_file(&conn, &child.to_string_lossy(), Some(id))
                        .unwrap();
                if fail_db {
                    // Fail after the folder's name update, to verify transaction
                    // rollback together with restoration of the disk spelling.
                    conn.execute_batch("CREATE TRIGGER block_case_rename BEFORE UPDATE ON files BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
                }
                assert_eq!(
                    rename_folder_with_conn(&conn, id, new_name.into(), &[]).is_err(),
                    fail_db
                );
                let expected = if fail_db { &old } else { &new };
                let entries: Vec<_> = std::fs::read_dir(&dir)
                    .unwrap()
                    .map(|e| e.unwrap().file_name())
                    .collect();
                assert_eq!(entries, vec![expected.file_name().unwrap()]);
                assert_eq!(
                    std::fs::read(expected.join("part.stl")).unwrap(),
                    b"original"
                );
                let folders = db::list_folders(&conn).unwrap();
                let folder = folders.iter().find(|f| f.id == id).unwrap();
                assert_eq!(folder.path, expected.to_string_lossy());
                assert_eq!(folder.name, if fail_db { old_name } else { new_name });
                assert_eq!(
                    db::get_file(&conn, file_id).unwrap().unwrap().path,
                    expected.join("part.stl").to_string_lossy()
                );
                std::fs::remove_dir_all(dir).unwrap();
            }
        }
    }

    #[test]
    fn rename_folder_compensates_when_db_update_fails() {
        let dir = unique_test_dir("rename_folder_compensation");
        std::fs::create_dir_all(dir.join("Alt")).unwrap();

        let conn = db::connect_in_memory().unwrap();
        let folder_id =
            db::insert_folder_with_parent(&conn, "Alt", None, &dir.join("Alt").to_string_lossy())
                .unwrap();
        // folders.path is UNIQUE: forces a DB error after the rename.
        db::insert_folder_with_parent(&conn, "Neu", None, &dir.join("Neu").to_string_lossy())
            .unwrap();

        let result = rename_folder_with_conn(&conn, folder_id, "Neu".to_string(), &[]);

        assert!(result.is_err());
        assert!(
            dir.join("Alt").exists(),
            "folder must be renamed back after the DB update failed"
        );
        assert!(
            !dir.join("Neu").is_dir() || std::fs::read_dir(dir.join("Neu")).unwrap().count() == 0
        );
    }

    fn db_file_path(conn: &Connection, id: i64) -> String {
        db::get_file(conn, id).unwrap().unwrap().path
    }

    #[test]
    fn rename_folder_carries_files_that_are_not_assigned_to_the_folder() {
        let tmp = unique_test_dir("rename_folder_unassigned_files");
        let deko = tmp.join("Deko");
        let deko2 = tmp.join("Deko2");
        std::fs::create_dir_all(deko.join("Sub")).unwrap();
        std::fs::create_dir_all(&deko2).unwrap();

        let conn = db::connect_in_memory().unwrap();
        let deko_id =
            db::insert_folder_with_parent(&conn, "Deko", None, &deko.to_string_lossy()).unwrap();
        db::insert_folder_with_parent(&conn, "Deko2", None, &deko2.to_string_lossy()).unwrap();
        let loose =
            db::test_insert_minimal_file(&conn, &deko.join("loose.3mf").to_string_lossy(), None)
                .unwrap();
        let loose_deep = db::test_insert_minimal_file(
            &conn,
            &deko.join("Sub").join("d.3mf").to_string_lossy(),
            None,
        )
        .unwrap();
        let sibling =
            db::test_insert_minimal_file(&conn, &deko2.join("x.3mf").to_string_lossy(), None)
                .unwrap();
        let trashed =
            db::test_insert_minimal_file(&conn, &deko.join("gone.3mf").to_string_lossy(), None)
                .unwrap();
        db::soft_delete_file(
            &conn,
            trashed,
            Some("/trash/1-gone.3mf"),
            "2026-01-01T00:00:00Z",
        )
        .unwrap();

        rename_folder_with_conn(&conn, deko_id, "Dekor".to_string(), &[])
            .expect("rename should succeed");

        let new = tmp.join("Dekor");
        assert_eq!(
            db_file_path(&conn, loose),
            new.join("loose.3mf").to_string_lossy()
        );
        assert_eq!(
            db_file_path(&conn, loose_deep),
            new.join("Sub").join("d.3mf").to_string_lossy()
        );
        assert_eq!(
            db_file_path(&conn, trashed),
            new.join("gone.3mf").to_string_lossy()
        );
        assert_eq!(
            db_file_path(&conn, sibling),
            deko2.join("x.3mf").to_string_lossy()
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn move_folder_carries_files_that_are_not_assigned_to_the_folder() {
        let tmp = unique_test_dir("move_folder_unassigned_files");
        let b_dir = tmp.join("A").join("B");
        let b2_dir = tmp.join("A").join("B2");
        let x_dir = tmp.join("X");
        std::fs::create_dir_all(b_dir.join("C")).unwrap();
        std::fs::create_dir_all(&b2_dir).unwrap();
        std::fs::create_dir_all(&x_dir).unwrap();

        let conn = db::connect_in_memory().unwrap();
        let b_id =
            db::insert_folder_with_parent(&conn, "B", None, &b_dir.to_string_lossy()).unwrap();
        let x_id =
            db::insert_folder_with_parent(&conn, "X", None, &x_dir.to_string_lossy()).unwrap();
        let loose = db::test_insert_minimal_file(
            &conn,
            &b_dir.join("C").join("l.3mf").to_string_lossy(),
            None,
        )
        .unwrap();
        let sibling =
            db::test_insert_minimal_file(&conn, &b2_dir.join("s.3mf").to_string_lossy(), None)
                .unwrap();
        let trashed =
            db::test_insert_minimal_file(&conn, &b_dir.join("gone.3mf").to_string_lossy(), None)
                .unwrap();
        db::soft_delete_file(&conn, trashed, None, "2026-01-01T00:00:00Z").unwrap();

        move_folder_with_conn(&conn, b_id, Some(x_id), &[]).expect("move should succeed");

        let new = x_dir.join("B");
        assert_eq!(
            db_file_path(&conn, loose),
            new.join("C").join("l.3mf").to_string_lossy()
        );
        assert_eq!(
            db_file_path(&conn, trashed),
            new.join("gone.3mf").to_string_lossy()
        );
        assert_eq!(
            db_file_path(&conn, sibling),
            b2_dir.join("s.3mf").to_string_lossy()
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rename_folder_rolls_back_disk_and_catalog_when_a_file_path_is_already_taken() {
        let tmp = unique_test_dir("rename_folder_path_collision");
        std::fs::create_dir_all(tmp.join("Alt")).unwrap();

        let conn = db::connect_in_memory().unwrap();
        let id =
            db::insert_folder_with_parent(&conn, "Alt", None, &tmp.join("Alt").to_string_lossy())
                .unwrap();
        let moving = db::test_insert_minimal_file(
            &conn,
            &tmp.join("Alt").join("a.3mf").to_string_lossy(),
            None,
        )
        .unwrap();
        // Stale entry (no folder on disk or in the catalog) that already holds the new path.
        let squatter = db::test_insert_minimal_file(
            &conn,
            &tmp.join("Neu").join("a.3mf").to_string_lossy(),
            None,
        )
        .unwrap();

        let result = rename_folder_with_conn(&conn, id, "Neu".to_string(), &[]);

        assert!(
            result.is_err(),
            "a colliding file path must fail the rename, not be skipped"
        );
        assert!(
            tmp.join("Alt").is_dir(),
            "the folder on disk must be renamed back"
        );
        assert!(!tmp.join("Neu").exists());
        let folder = db::list_folders(&conn)
            .unwrap()
            .into_iter()
            .find(|f| f.id == id)
            .unwrap();
        assert_eq!(folder.name, "Alt");
        assert_eq!(folder.path, tmp.join("Alt").to_string_lossy());
        assert_eq!(
            db_file_path(&conn, moving),
            tmp.join("Alt").join("a.3mf").to_string_lossy()
        );
        assert_eq!(
            db_file_path(&conn, squatter),
            tmp.join("Neu").join("a.3mf").to_string_lossy()
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Parent approved the way the dialog does it: picked in the folder dialog.
    fn picked_parent(name: &str) -> (PathBuf, ApprovedTargets, ApprovedCatalogParents) {
        let parent = unique_test_dir(name);
        let picked = ApprovedTargets::default();
        picked.approve(&parent);
        (parent, picked, ApprovedCatalogParents::default())
    }

    #[test]
    fn new_catalog_dir_name_accepts_ordinary_names() {
        let longest = "a".repeat(MAX_DIR_NAME_BYTES);
        for name in [
            "3D-Katalog",
            "Meine Modelle",
            "Catálogo 3D",
            ".versteckt",
            "a.b",
            "CONSOLE",
            longest.as_str(),
        ] {
            assert!(
                validate_new_catalog_dir_name(name).is_ok(),
                "{name} should be allowed"
            );
        }
    }

    #[test]
    fn new_catalog_dir_name_rejects_empty_forbidden_and_reserved_names() {
        let too_long = "ä".repeat(128); // 256 bytes
        for name in [
            "",
            "   ",
            "a/b",
            "a\\b",
            "3D:Katalog",
            "a*",
            "a?",
            "a\"b",
            "a<b",
            "a>b",
            "a|b",
            "a\u{7}b",
            ".",
            "..",
            "Katalog.",
            "Katalog ",
            "CON",
            "nul.txt",
            "Com1",
            "CONIN$",
            "conout$.log",
            "COM¹",
            "lpt³",
            too_long.as_str(),
        ] {
            let err = validate_new_catalog_dir_name(name).expect_err(name);
            assert!(err.expected, "{name} is a user mistake, not a fault");
        }
        assert!(validate_new_catalog_dir_name("3D:Katalog")
            .unwrap_err()
            .is(ErrorCode::FolderNameForbiddenChar, &[":"]));
        assert!(validate_new_catalog_dir_name(&too_long)
            .unwrap_err()
            .is(ErrorCode::FolderNameTooLong, &[]));
    }

    #[test]
    fn new_catalog_dir_cannot_escape_the_parent() {
        let (base, picked, suggested) = picked_parent("catalog_dir_traversal");
        let parent = base.join("eltern");
        std::fs::create_dir_all(&parent).unwrap();
        picked.approve(&parent);

        for name in ["..", "../raus", "/tmp/raus", "..\\raus"] {
            assert!(
                create_catalog_dir_at(&picked, &suggested, &[], &parent, name).is_err(),
                "{name} must be rejected"
            );
        }
        assert!(!base.join("raus").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn new_catalog_dir_requires_a_parent_picked_or_suggested_by_the_app() {
        let parent = unique_test_dir("catalog_dir_unapproved");
        let picked = ApprovedTargets::default();
        let suggested = ApprovedCatalogParents::default();

        let err =
            create_catalog_dir_at(&picked, &suggested, &[], &parent, "3D-Katalog").unwrap_err();
        assert!(
            !err.expected,
            "an unapproved parent means a misbehaving frontend"
        );
        assert!(!parent.join("3D-Katalog").exists());

        // The Documents suggestion is allowed as a parent, but never becomes an
        // extraction target itself.
        suggested.approve(&parent);
        let created =
            create_catalog_dir_at(&picked, &suggested, &[], &parent, "3D-Katalog").unwrap();
        assert!(created.is_dir());
        assert!(
            !picked.contains(&parent),
            "the suggestion must not widen the extraction allowlist"
        );
        assert!(picked.contains(&created));
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn new_catalog_dir_is_created_and_approved() {
        let (parent, picked, suggested) = picked_parent("catalog_dir_create");

        assert_eq!(
            catalog_dir_state(&parent, &parent.join("3D-Katalog")).unwrap(),
            CatalogDirState::New
        );
        let created =
            create_catalog_dir_at(&picked, &suggested, &[], &parent, "3D-Katalog").unwrap();
        assert_eq!(created, parent.join("3D-Katalog"));
        assert!(created.is_dir());
        assert!(
            picked.contains(&created),
            "the new folder counts as picked in the app"
        );
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn existing_catalog_dir_is_reused_without_error() {
        let (parent, picked, suggested) = picked_parent("catalog_dir_reuse");
        std::fs::create_dir(parent.join("3D-Katalog")).unwrap();
        std::fs::write(parent.join("3D-Katalog").join("model.3mf"), b"x").unwrap();

        assert_eq!(
            catalog_dir_state(&parent, &parent.join("3D-Katalog")).unwrap(),
            CatalogDirState::ExistingDir
        );
        let reused =
            create_catalog_dir_at(&picked, &suggested, &[], &parent, "3D-Katalog").unwrap();
        assert_eq!(reused, parent.join("3D-Katalog"));
        assert!(
            reused.join("model.3mf").exists(),
            "existing content stays untouched"
        );
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn a_file_with_the_catalog_dir_name_is_an_expected_error() {
        let (parent, picked, suggested) = picked_parent("catalog_dir_file");
        std::fs::write(parent.join("3D-Katalog"), b"x").unwrap();

        assert_eq!(
            catalog_dir_state(&parent, &parent.join("3D-Katalog")).unwrap(),
            CatalogDirState::ExistingFile
        );
        let err =
            create_catalog_dir_at(&picked, &suggested, &[], &parent, "3D-Katalog").unwrap_err();
        assert!(err.expected);
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_with_the_catalog_dir_name_is_never_reused_or_approved() {
        let (parent, picked, suggested) = picked_parent("catalog_dir_symlink");
        let elsewhere = unique_test_dir("catalog_dir_symlink_target");
        std::os::unix::fs::symlink(&elsewhere, parent.join("3D-Katalog")).unwrap();

        assert_eq!(
            catalog_dir_state(&parent, &parent.join("3D-Katalog")).unwrap(),
            CatalogDirState::Link
        );
        let err =
            create_catalog_dir_at(&picked, &suggested, &[], &parent, "3D-Katalog").unwrap_err();
        assert!(err.expected);
        assert!(!picked.contains(&parent.join("3D-Katalog")));
        assert!(!picked.contains(&elsewhere));
        let _ = std::fs::remove_dir_all(&parent);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    #[test]
    fn new_catalog_dir_inside_a_sensitive_dir_is_rejected() {
        let (parent, picked, suggested) = picked_parent("catalog_dir_sensitive");

        assert!(create_catalog_dir_at(
            &picked,
            &suggested,
            std::slice::from_ref(&parent),
            &parent,
            "3D-Katalog"
        )
        .is_err());
        assert!(!parent.join("3D-Katalog").exists());
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn create_dir_errors_the_user_can_fix_are_expected() {
        use std::io::{Error, ErrorKind};
        assert!(map_catalog_dir_io_error(Error::from(ErrorKind::PermissionDenied)).expected);
        assert!(map_catalog_dir_io_error(Error::from(ErrorKind::InvalidFilename)).expected);
        #[cfg(target_os = "linux")]
        {
            let err = map_catalog_dir_io_error(Error::from_raw_os_error(36)); // ENAMETOOLONG
            assert!(err.expected);
            assert!(err.is(ErrorCode::CatalogDirNameTooLong, &[]), "{err:?}");
        }
        assert!(!map_catalog_dir_io_error(Error::other("disk on fire")).expected);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_overlong_path_is_reported_as_an_expected_error() {
        // Each name is valid on its own, but the whole path exceeds PATH_MAX.
        let (parent, picked, suggested) = picked_parent("catalog_dir_long_path");
        let mut deep = parent.clone();
        let segment = "d".repeat(250);
        while deep.as_os_str().len() < 4200 {
            deep = deep.join(&segment);
        }
        picked.approve(&deep);
        let err = create_catalog_dir_at(&picked, &suggested, &[], &deep, "3D-Katalog").unwrap_err();
        assert!(err.expected, "{err}");
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn registering_a_base_dir_requires_it_to_be_picked_in_the_app() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let dir = unique_test_dir("register-unapproved");
        let approved = ApprovedTargets::default();

        let err = register_picked_catalog_base_dir(&conn, &approved, &[], &dir).unwrap_err();
        assert!(!err.expected);
        assert!(
            db::list_folders(&conn).unwrap().is_empty(),
            "no folder row, so no new extraction target"
        );

        approved.approve(&dir);
        assert!(
            register_picked_catalog_base_dir(&conn, &approved, std::slice::from_ref(&dir), &dir)
                .is_err(),
            "sensitive dirs stay off-limits"
        );
        let folder = register_picked_catalog_base_dir(&conn, &approved, &[], &dir).unwrap();
        assert_eq!(folder.path, dir.to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod companion_tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    /// A folder tree `catalog/Deko/sub` with one model and one companion in `sub`, and a
    /// sibling `catalog/Deko2` with a model of its own.
    struct Tree {
        conn: Connection,
        catalog: PathBuf,
        model: i64,
        companion: i64,
        other_companion: i64,
        deko: i64,
        target: i64,
    }

    fn tree(name: &str) -> Tree {
        let catalog = unique_test_dir(name).canonicalize().unwrap();
        let conn = db::connect_in_memory().unwrap();
        let root =
            db::insert_folder_with_parent(&conn, "catalog", None, &catalog.to_string_lossy())
                .unwrap();
        let folder = |parent: i64, relative: &str| {
            let path = catalog.join(relative);
            std::fs::create_dir_all(&path).unwrap();
            db::insert_folder_with_parent(
                &conn,
                relative.rsplit('/').next().unwrap(),
                Some(parent),
                &path.to_string_lossy(),
            )
            .unwrap()
        };
        let deko = folder(root, "Deko");
        let sub = folder(deko, "Deko/sub");
        let deko2 = folder(root, "Deko2");
        let target = folder(root, "Target");
        let model = |folder_id: i64, relative: &str| {
            let path = catalog.join(relative);
            std::fs::write(&path, b"model").unwrap();
            let id = db::test_insert_minimal_file(&conn, &path.to_string_lossy(), Some(folder_id))
                .unwrap();
            let extras = path.with_file_name(format!(
                "{}_extras",
                path.file_stem().unwrap().to_string_lossy()
            ));
            std::fs::create_dir_all(&extras).unwrap();
            let companion = extras.join("pic.png");
            std::fs::write(&companion, PNG).unwrap();
            let row = db::companions::insert_companion(
                &conn,
                id,
                "pic.png",
                &companion.to_string_lossy(),
                "image",
                None,
                "now",
            )
            .unwrap();
            (id, row)
        };
        let (model_id, companion) = model(sub, "Deko/sub/Foo.3mf");
        let (_, other_companion) = model(deko2, "Deko2/Bar.3mf");
        Tree {
            conn,
            catalog,
            model: model_id,
            companion,
            other_companion,
            deko,
            target,
        }
    }

    fn path_of(tree: &Tree, companion: i64) -> PathBuf {
        PathBuf::from(
            db::companions::get_companion(&tree.conn, companion)
                .unwrap()
                .unwrap()
                .path,
        )
    }

    #[test]
    fn renaming_a_folder_carries_the_companion_paths_of_everything_below_it() {
        let t = tree("folder_rename_companions");
        rename_folder_with_conn(&t.conn, t.deko, "Decor".into(), &[]).unwrap();
        let moved = path_of(&t, t.companion);
        assert_eq!(moved, t.catalog.join("Decor/sub/Foo_extras/pic.png"));
        assert!(moved.is_file(), "the file moved with its folder");
        assert_eq!(
            path_of(&t, t.other_companion),
            t.catalog.join("Deko2/Bar_extras/pic.png"),
            "a folder with a similar name is untouched"
        );
        assert!(path_of(&t, t.other_companion).is_file());
    }

    #[test]
    fn moving_a_folder_carries_the_companion_paths_too() {
        let t = tree("folder_move_companions");
        move_folder_with_conn(&t.conn, t.deko, Some(t.target), &[]).unwrap();
        let moved = path_of(&t, t.companion);
        assert_eq!(moved, t.catalog.join("Target/Deko/sub/Foo_extras/pic.png"));
        assert!(moved.is_file());
        let model = db::get_file(&t.conn, t.model).unwrap().unwrap();
        assert!(Path::new(&model.path).is_file());
    }
}
