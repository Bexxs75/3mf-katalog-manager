use super::runtime_environment::{DesktopFeature, RuntimeEnvironment};
use super::*;
use crate::db::models::RegisteredSlicer;

/// The frontend's view of a `registered_slicers` entry.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlicerDto {
    pub id: String,
    pub name: String,
    pub executable_path: String,
}
fn slicer_dto(r: &RegisteredSlicer) -> SlicerDto {
    SlicerDto {
        id: r.id.to_string(),
        name: r.name.clone(),
        executable_path: r.executable_path.clone(),
    }
}
/// True when both paths name the same file: identical text, or both resolve
/// (symlinks, `..`) to the same target. A stored path that no longer resolves
/// (program removed) can only match literally, which is all that is needed to
/// avoid the UNIQUE collision.
fn same_executable(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}
/// Shared by manual registration and the auto-scan, so both treat the same
/// program reached through different paths as one entry.
fn find_registered_by_path<'a>(
    registered: &'a [RegisteredSlicer],
    path: &str,
) -> Option<&'a RegisteredSlicer> {
    registered
        .iter()
        .find(|r| same_executable(&r.executable_path, path))
}
/// Core logic of the registration, without a dialog, so it's testable.
pub(crate) fn register_slicer_with_conn(
    conn: &Connection,
    name: String,
    executable_path: String,
) -> CmdResult<SlicerDto> {
    validate_slicer_path(&executable_path)?;
    // Choosing a program that is already registered (directly, or through a symlink
    // or another path to the same file) is not an error: hand back the existing
    // entry unchanged instead of tripping the UNIQUE constraint.
    let existing = db::list_registered_slicers(conn).map_err(|e| e.to_string())?;
    if let Some(found) = find_registered_by_path(&existing, &executable_path) {
        return Ok(slicer_dto(found));
    }
    let id = db::insert_registered_slicer(conn, &name, &executable_path, false)
        .map_err(|e| e.to_string())?;
    Ok(SlicerDto {
        id: id.to_string(),
        name,
        executable_path,
    })
}
/// Opens the file dialog in the backend: the path only comes from the user's
/// pick, never as a string from the frontend. async, because a synchronous
/// command runs on the thread GTK needs for the dialog (deadlock).
#[tauri::command]
pub async fn pick_and_register_slicer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<Option<SlicerDto>> {
    environment.require_desktop(DesktopFeature::Slicer)?;
    let dialog = app.dialog().file();
    #[cfg(target_os = "windows")]
    let dialog = dialog.add_filter("Programme", &["exe"]);
    let picked = dialog.blocking_pick_file();
    let Some(picked) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let name = picked
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Slicer")
        .to_string();
    let executable_path = picked.to_string_lossy().to_string();
    let conn = lock_db(&state)?;
    register_slicer_with_conn(&conn, name, executable_path).map(Some)
}
#[tauri::command]
pub fn list_registered_slicers(
    state: State<AppState>,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<Vec<SlicerDto>> {
    environment.require_desktop(DesktopFeature::Slicer)?;
    let conn = lock_db(&state)?;
    db::list_registered_slicers(&conn)
        .map_err(|e| e.to_string().into())
        .map(|rows| {
            rows.into_iter()
                .map(|r| SlicerDto {
                    id: r.id.to_string(),
                    name: r.name,
                    executable_path: r.executable_path,
                })
                .collect()
        })
}
// `open_in_slicer` only starts registered slicers (`slicer_id`), never a free
// path. This check runs on registration and again on every start: the path must
// (still) point to an existing executable file.
fn validate_slicer_path(slicer_path: &str) -> CmdResult<()> {
    let path = Path::new(slicer_path);
    // A missing slicer executable (uninstalled, moved) is a normal situation for the
    // user to fix, not an application fault.
    let metadata =
        std::fs::metadata(path).map_err(|_| CmdError::coded(ErrorCode::SlicerExeNotFound))?;
    if !metadata.is_file() {
        return Err(CmdError::coded(ErrorCode::SlicerPathNotFile));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(CmdError::coded(ErrorCode::SlicerPathNotExecutable));
        }
    }
    #[cfg(windows)]
    {
        let is_exe = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !is_exe {
            return Err(CmdError::coded(ErrorCode::SlicerPathNotExe));
        }
    }
    Ok(())
}
/// Checks the model argument for the slicer: a leading "-" would be a CLI flag,
/// and only sliceable files are allowed.
fn validate_slicer_target_file(file_path: &str) -> CmdResult<()> {
    let path = Path::new(file_path);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "invalid model file path".to_string())?;
    if file_path.starts_with('-') || file_name.starts_with('-') {
        return Err("model file path must not start with '-'".into());
    }
    if !is_sliceable_extension(path) {
        return Err("model file must be a .3mf or .stl file".into());
    }
    if !std::fs::metadata(path)
        .map(|m| m.is_file())
        .unwrap_or(false)
    {
        // The model file was deleted or moved outside the app - a normal situation,
        // not an application fault.
        return Err(CmdError::coded(ErrorCode::ModelFileNotFound));
    }
    Ok(())
}
/// Result of the registry/security resolution: both paths are already checked
/// by `validate_slicer_path`/`validate_slicer_target_file`.
struct ResolvedSlicerLaunch {
    executable_path: String,
    model_path: String,
}
/// Resolution and checks without starting a process, so it's testable without side effects.
fn resolve_registered_slicer_and_model(
    conn: &Connection,
    file_id: &str,
    slicer_id: &str,
) -> CmdResult<ResolvedSlicerLaunch> {
    let id: i64 = file_id.parse().map_err(|_| "invalid file id".to_string())?;
    let sid: i64 = slicer_id
        .parse()
        .map_err(|_| "invalid slicer id".to_string())?;
    let file = db::get_file(conn, id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "file not found".to_string())?;
    let slicer = db::get_registered_slicer(conn, sid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "slicer not registered".to_string())?;
    validate_slicer_path(&slicer.executable_path)?;
    validate_slicer_target_file(&file.path)?;
    Ok(ResolvedSlicerLaunch {
        executable_path: slicer.executable_path,
        model_path: file.path,
    })
}
/// The `.app` bundle a macOS slicer executable lives in: `<path>/<Name>.app/Contents/MacOS/<bin>`.
/// `None` for a bare binary or any other layout. Read by hand (not `Path`) so it behaves the same on every system.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_app_bundle(executable_path: &str) -> Option<&str> {
    let (bundle, bin) = executable_path.split_once(".app/Contents/MacOS/")?;
    if bin.is_empty() || bin.contains('/') || bundle.is_empty() || bundle.ends_with('/') {
        return None;
    }
    Some(&executable_path[..bundle.len() + ".app".len()])
}
/// Arguments for `/usr/bin/open` that start the slicer through Launch Services, so macOS holds the slicer
/// (not this app) responsible for the files and folders it touches (#180). `-n` is required: without it `open`
/// drops `--args` when the slicer is already running. `files` are already checked (no leading '-').
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_open_args(executable_path: &str, files: &[String]) -> Option<Vec<String>> {
    let bundle = macos_app_bundle(executable_path)?;
    // #264: with "only one instance", OrcaSlicer's new process passes its command line on and
    // garbles non-ASCII paths. Those go as an open event to the running app instead; all others
    // keep the new instance, so a slicer that allows several does not change behaviour.
    let mut args = if files.iter().all(|file| file.is_ascii()) {
        vec![
            "-n".to_string(),
            "-a".to_string(),
            bundle.to_string(),
            "--args".to_string(),
        ]
    } else {
        vec!["-a".to_string(), bundle.to_string()]
    };
    args.extend(files.iter().cloned());
    Some(args)
}
/// The real process start, deliberately not unit-tested. `args` are the model files, already checked.
fn spawn_slicer(executable_path: &str, args: &[String]) -> CmdResult<()> {
    #[cfg(target_os = "macos")]
    if let Some(open_args) = macos_open_args(executable_path, args) {
        let output = std::process::Command::new("/usr/bin/open")
            .args(&open_args)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "could not start the slicer via open ({}): {}",
                output.status,
                detail.trim()
            )
            .into());
        }
        return Ok(());
    }
    let mut cmd = std::process::Command::new(executable_path);
    cmd.args(args);
    super::external_env::sanitize_external_command(&mut cmd);
    if let Some(parent) = std::path::Path::new(executable_path).parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}
fn launch_slicer(resolved: &ResolvedSlicerLaunch) -> CmdResult<()> {
    spawn_slicer(
        &resolved.executable_path,
        std::slice::from_ref(&resolved.model_path),
    )
}
fn open_in_slicer_with_conn(conn: &Connection, file_id: &str, slicer_id: &str) -> CmdResult<()> {
    let resolved = resolve_registered_slicer_and_model(conn, file_id, slicer_id)?;
    launch_slicer(&resolved)
}
#[tauri::command]
pub fn open_in_slicer(
    state: State<AppState>,
    file_id: String,
    slicer_id: String,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<()> {
    environment.require_desktop(DesktopFeature::Slicer)?;
    let conn = lock_db(&state)?;
    open_in_slicer_with_conn(&conn, &file_id, &slicer_id)
}

/// Most files one "open several in the slicer" call may carry (one command line, or one start each).
pub(crate) const SLICER_OPEN_MAX_FILES: usize = 50;
/// Above this many files (so from six on) opening them in the slicer needs the user's confirmation first,
/// whatever the slicer: one that takes every file in one start still loads them all at once, and one that
/// does not is started once per file and opens that many windows. The manual and the test scenarios say the same.
pub(crate) const SLICER_CONFIRM_ABOVE: usize = 5;

/// How a slicer takes several files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManyMode {
    /// One start with every file as an argument.
    OneStart,
    /// One start per file (the slicer is not known to take several files).
    EachFile,
}

/// Whether the slicer behind this executable is documented to take several model files on its command line.
/// Documented (usage text in each project's source or `--help`): Bambu Studio and OrcaSlicer
/// (`[ file.3mf/file.stl ... ]`), PrusaSlicer and SuperSlicer (`[ file.stl ... ]`), Cura (`file` argument with
/// `nargs="*"`). Nothing is documented for Creality Print or for a slicer the user registered by hand, so those
/// get one start per file. Judged by the file name of the executable, not by the free-text registry name.
fn many_mode_for(executable_path: &str) -> ManyMode {
    // By hand, not `Path::file_stem`: a Windows path has to be read the same way on every system.
    let file_name = executable_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let stem: String = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    const MANY: &[&str] = &[
        "bambustudio",
        "orcaslicer",
        "prusaslicer",
        "superslicer",
        "ultimakercura",
    ];
    if stem == "cura" || MANY.iter().any(|name| stem.starts_with(name)) {
        ManyMode::OneStart
    } else {
        ManyMode::EachFile
    }
}

struct ResolvedManyLaunch {
    executable_path: String,
    model_paths: Vec<String>,
}

/// Everything checked before anything starts: list shape, the slicer, every file. One bad entry fails the
/// whole call, so no slicer is ever started for part of the list.
fn resolve_registered_slicer_and_models(
    conn: &Connection,
    file_ids: &[String],
    slicer_id: &str,
) -> CmdResult<ResolvedManyLaunch> {
    if file_ids.is_empty() {
        return Err(CmdError::coded(ErrorCode::SlicerOpenEmpty));
    }
    if file_ids.len() > SLICER_OPEN_MAX_FILES {
        return Err(CmdError::coded_with(
            ErrorCode::SlicerOpenTooMany,
            [SLICER_OPEN_MAX_FILES],
        ));
    }
    let mut ids = Vec::with_capacity(file_ids.len());
    for raw in file_ids {
        let id: i64 = raw.parse().map_err(|_| "invalid file id".to_string())?;
        if ids.contains(&id) {
            return Err(CmdError::coded(ErrorCode::SlicerOpenDuplicate));
        }
        ids.push(id);
    }
    let sid: i64 = slicer_id
        .parse()
        .map_err(|_| "invalid slicer id".to_string())?;
    let slicer = db::get_registered_slicer(conn, sid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "slicer not registered".to_string())?;
    validate_slicer_path(&slicer.executable_path)?;
    let mut model_paths = Vec::with_capacity(ids.len());
    for id in ids {
        let file = db::get_file(conn, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "file not found".to_string())?;
        validate_slicer_target_file(&file.path)?;
        model_paths.push(file.path);
    }
    Ok(ResolvedManyLaunch {
        executable_path: slicer.executable_path,
        model_paths,
    })
}

/// What `open_in_slicer_many` reports. `needs_confirmation`: nothing was started; more than
/// `SLICER_CONFIRM_ABOVE` files were given, so the user has to confirm and the call repeats with `confirmed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenManyOutcome {
    pub started: usize,
    pub needs_confirmation: bool,
    /// True when the files went to the slicer in one start.
    pub one_start: bool,
}

/// The argument lists of the processes to start, in order: one list with every file, or one list per file.
fn start_plan(mode: ManyMode, model_paths: &[String]) -> Vec<Vec<String>> {
    match mode {
        ManyMode::OneStart => vec![model_paths.to_vec()],
        ManyMode::EachFile => model_paths.iter().map(|p| vec![p.clone()]).collect(),
    }
}

/// The start logic without the process start (`start` is the seam): decides the mode and the confirmation and
/// then hands the argument lists over one at a time.
fn open_many_with(
    resolved: &ResolvedManyLaunch,
    confirmed: bool,
    mut start: impl FnMut(&str, &[String]) -> CmdResult<()>,
) -> CmdResult<OpenManyOutcome> {
    let mode = many_mode_for(&resolved.executable_path);
    let count = resolved.model_paths.len();
    let one_start = mode == ManyMode::OneStart;
    if count > SLICER_CONFIRM_ABOVE && !confirmed {
        return Ok(OpenManyOutcome {
            started: 0,
            needs_confirmation: true,
            one_start,
        });
    }
    let mut started = 0;
    for args in start_plan(mode, &resolved.model_paths) {
        start(&resolved.executable_path, &args)?;
        started += 1;
    }
    Ok(OpenManyOutcome {
        started,
        needs_confirmation: false,
        one_start,
    })
}

fn open_in_slicer_many_with_conn(
    conn: &Connection,
    file_ids: &[String],
    slicer_id: &str,
    confirmed: bool,
) -> CmdResult<OpenManyOutcome> {
    let resolved = resolve_registered_slicer_and_models(conn, file_ids, slicer_id)?;
    open_many_with(&resolved, confirmed, spawn_slicer)
}

/// Opens several catalog files in one registered slicer. Like `open_in_slicer`, only ids go in; paths come
/// from the catalog and the slicer registry.
#[tauri::command]
pub fn open_in_slicer_many(
    state: State<AppState>,
    file_ids: Vec<String>,
    slicer_id: String,
    confirmed: Option<bool>,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<OpenManyOutcome> {
    environment.require_desktop(DesktopFeature::Slicer)?;
    let conn = lock_db(&state)?;
    open_in_slicer_many_with_conn(&conn, &file_ids, &slicer_id, confirmed.unwrap_or(false))
}
/// Runs the auto-detection and adds new slicers (`is_auto_detected`) to the
/// registry; known paths are skipped (UNIQUE). Returns the complete registry.
#[tauri::command]
pub fn scan_installed_slicers(
    state: State<AppState>,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<Vec<SlicerDto>> {
    environment.require_desktop(DesktopFeature::Slicer)?;
    let conn = lock_db(&state)?;
    let existing = db::list_registered_slicers(&conn).map_err(|e| e.to_string())?;
    let mut known = existing;
    for detected in detect_slicers() {
        if find_registered_by_path(&known, &detected.path).is_some() {
            continue;
        }
        // Best effort: a single failing insert (e.g. a race with a parallel scan) must
        // not abort detecting the other slicers.
        if let Ok(id) = db::insert_registered_slicer(&conn, &detected.name, &detected.path, true) {
            // Also guards against two detected paths that resolve to the same file.
            known.push(RegisteredSlicer {
                id,
                name: detected.name.clone(),
                executable_path: detected.path.clone(),
                is_auto_detected: true,
            });
        }
    }
    db::list_registered_slicers(&conn)
        .map_err(|e| e.to_string().into())
        .map(|rows| {
            rows.into_iter()
                .map(|r| SlicerDto {
                    id: r.id.to_string(),
                    name: r.name,
                    executable_path: r.executable_path,
                })
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_app_bundle_is_derived_from_the_executable_path() {
        assert_eq!(
            macos_app_bundle("/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer"),
            Some("/Applications/OrcaSlicer.app")
        );
        assert_eq!(
            macos_app_bundle("/Users/a b/Apps/Bambu Studio.app/Contents/MacOS/BambuStudio"),
            Some("/Users/a b/Apps/Bambu Studio.app")
        );
        assert_eq!(macos_app_bundle("/usr/local/bin/prusa-slicer"), None);
        assert_eq!(
            macos_app_bundle("/Applications/X.app/Contents/MacOS/"),
            None
        );
        assert_eq!(
            macos_app_bundle("/Applications/X.app/Contents/MacOS/a/b"),
            None
        );
        assert_eq!(macos_app_bundle("C:\\Slicer\\slicer.exe"), None);
    }

    #[test]
    fn macos_open_args_use_new_instance_and_keep_file_order() {
        let files = vec!["/m/a b.3mf".to_string(), "/m/c.stl".to_string()];
        assert_eq!(
            macos_open_args(
                "/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer",
                &files
            ),
            Some(vec![
                "-n".into(),
                "-a".into(),
                "/Applications/OrcaSlicer.app".into(),
                "--args".into(),
                "/m/a b.3mf".into(),
                "/m/c.stl".into(),
            ])
        );
        assert_eq!(macos_open_args("/usr/bin/slicer", &files), None);
    }

    #[test]
    fn macos_open_args_hand_non_ascii_paths_over_as_open_event() {
        // #264: OrcaSlicer's single-instance hand-over garbles such paths from the command line.
        let files = vec!["/m/a.stl".to_string(), "/m/W\u{fc}rfel.stl".to_string()];
        assert_eq!(
            macos_open_args(
                "/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer",
                &files
            ),
            Some(vec![
                "-a".into(),
                "/Applications/OrcaSlicer.app".into(),
                "/m/a.stl".into(),
                "/m/W\u{fc}rfel.stl".into(),
            ])
        );
    }

    #[test]
    fn validate_slicer_path_rejects_missing_file() {
        let err = validate_slicer_path("/does/not/exist/slicer").unwrap_err();
        // A slicer that's been uninstalled/moved is normal feedback, not a fault.
        assert!(
            err.expected,
            "a missing slicer executable must be an expected error"
        );
    }
    #[test]
    fn validate_slicer_path_rejects_directory() {
        let dir = std::env::temp_dir();
        assert!(validate_slicer_path(dir.to_str().unwrap()).is_err());
    }
    #[test]
    fn open_in_slicer_rejects_an_unregistered_slicer_id() {
        let dir = unique_test_dir("open_in_slicer_rejects");
        std::fs::create_dir_all(&dir).unwrap();
        let model_path = dir.join("model.3mf");
        std::fs::write(&model_path, b"CONTENT").unwrap();

        let conn = db::connect_in_memory().unwrap();
        let file_id =
            db::test_insert_minimal_file(&conn, &model_path.to_string_lossy(), None).unwrap();
        let result =
            resolve_registered_slicer_and_model(&conn, &file_id.to_string(), "not-a-registered-id");
        assert!(result.is_err());
    }
    #[test]
    fn a_registered_slicer_resolves_to_a_validated_executable_and_model_path() {
        // Only the resolution, without starting a process.
        let dir = unique_test_dir("open_in_slicer_resolve");
        std::fs::create_dir_all(&dir).unwrap();
        let model_path = dir.join("model.3mf");
        std::fs::write(&model_path, b"CONTENT").unwrap();

        let conn = db::connect_in_memory().unwrap();
        let file_id =
            db::test_insert_minimal_file(&conn, &model_path.to_string_lossy(), None).unwrap();
        // current_exe() exists and is executable, on Windows too (/bin/true isn't).
        let fake_slicer = std::env::current_exe().unwrap();
        let slicer = register_slicer_with_conn(
            &conn,
            "Test Slicer".into(),
            fake_slicer.to_string_lossy().to_string(),
        )
        .unwrap();

        let resolved =
            resolve_registered_slicer_and_model(&conn, &file_id.to_string(), &slicer.id).unwrap();

        assert_eq!(resolved.executable_path, fake_slicer.to_string_lossy());
        assert_eq!(resolved.model_path, model_path.to_string_lossy());
    }
    #[test]
    fn registering_the_same_file_twice_is_idempotent() {
        let conn = db::connect_in_memory().unwrap();
        let exe = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let first = register_slicer_with_conn(&conn, "Orca".into(), exe.clone()).unwrap();
        let second = register_slicer_with_conn(&conn, "Other name".into(), exe).unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(
            second.name, "Orca",
            "the existing entry must stay unchanged"
        );
        assert_eq!(db::list_registered_slicers(&conn).unwrap().len(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn registering_a_symlink_to_a_registered_file_returns_the_existing_entry() {
        let dir = unique_test_dir("register_slicer_symlink");
        let link = dir.join("orca-slicer");
        std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &link).unwrap();
        let conn = db::connect_in_memory().unwrap();
        let real = register_slicer_with_conn(
            &conn,
            "Orca".into(),
            std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .to_string(),
        )
        .unwrap();
        let via_link = register_slicer_with_conn(
            &conn,
            "orca-slicer".into(),
            link.to_string_lossy().to_string(),
        );
        let rows = db::list_registered_slicers(&conn).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(via_link.unwrap().id, real.id);
        assert_eq!(rows.len(), 1);
    }
    #[test]
    fn registering_two_different_files_creates_two_entries() {
        let dir = unique_test_dir("register_slicer_two_files");
        // Windows accepts a slicer only by its `.exe` ending.
        let other = dir.join(if cfg!(windows) {
            "other-slicer.exe"
        } else {
            "other-slicer"
        });
        std::fs::copy(std::env::current_exe().unwrap(), &other).unwrap();
        let conn = db::connect_in_memory().unwrap();
        let a = register_slicer_with_conn(
            &conn,
            "A".into(),
            std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .to_string(),
        )
        .unwrap();
        let b = register_slicer_with_conn(&conn, "B".into(), other.to_string_lossy().to_string())
            .unwrap();
        let rows = db::list_registered_slicers(&conn).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_ne!(a.id, b.id);
        assert_eq!(rows.len(), 2);
    }
    #[cfg(unix)]
    #[test]
    fn find_registered_by_path_matches_canonically_equal_paths_and_literal_missing_ones() {
        let dir = unique_test_dir("find_registered_by_path");
        let real = dir.join("real");
        std::fs::write(&real, b"x").unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let registered = vec![
            RegisteredSlicer {
                id: 1,
                name: "Real".into(),
                executable_path: real.to_string_lossy().to_string(),
                is_auto_detected: true,
            },
            RegisteredSlicer {
                id: 2,
                name: "Gone".into(),
                executable_path: "/does/not/exist/slicer".into(),
                is_auto_detected: false,
            },
        ];
        let via_link = find_registered_by_path(&registered, &link.to_string_lossy()).map(|r| r.id);
        let gone = find_registered_by_path(&registered, "/does/not/exist/slicer").map(|r| r.id);
        let unknown = find_registered_by_path(&registered, "/does/not/exist/else").map(|r| r.id);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(via_link, Some(1));
        assert_eq!(gone, Some(2));
        assert_eq!(unknown, None);
    }
    #[test]
    fn validate_slicer_target_file_rejects_flags_unsupported_types_and_missing_files() {
        let dir = unique_test_dir("validate_slicer_target");
        let model = dir.join("modell.3mf");
        std::fs::write(&model, b"x").unwrap();
        let stl = dir.join("modell.STL");
        std::fs::write(&stl, b"x").unwrap();
        let other = dir.join("notiz.txt");
        std::fs::write(&other, b"x").unwrap();
        let flag = dir.join("--export-gcode.3mf");
        std::fs::write(&flag, b"x").unwrap();
        let stp = dir.join("modell.stp");
        std::fs::write(&stp, b"x").unwrap();

        let ok_3mf = validate_slicer_target_file(&model.to_string_lossy());
        let ok_stl = validate_slicer_target_file(&stl.to_string_lossy());
        let bad_ext = validate_slicer_target_file(&other.to_string_lossy());
        let bad_flag = validate_slicer_target_file(&flag.to_string_lossy());
        let bad_bare_flag = validate_slicer_target_file("--version");
        let bad_missing = validate_slicer_target_file(&dir.join("weg.3mf").to_string_lossy());
        let bad_dir = validate_slicer_target_file(&dir.to_string_lossy());
        let bad_stp = validate_slicer_target_file(&stp.to_string_lossy());

        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            ok_3mf.is_ok(),
            "a real .3mf file must still open: {ok_3mf:?}"
        );
        assert!(
            ok_stl.is_ok(),
            "extension check must be case-insensitive: {ok_stl:?}"
        );
        assert!(bad_ext.is_err(), "unsupported extension must be rejected");
        assert!(
            bad_flag.is_err(),
            "a file name starting with '-' must be rejected"
        );
        assert!(bad_bare_flag.is_err(), "a bare CLI flag must be rejected");
        assert!(bad_missing.is_err(), "a non-existent file must be rejected");
        assert!(
            bad_missing.as_ref().unwrap_err().expected,
            "a model file deleted outside the app is normal feedback, not a fault"
        );
        assert!(bad_dir.is_err(), "a directory must be rejected");
        // .stp can be cataloged, but not launched in a slicer.
        assert!(
            bad_stp.is_err(),
            "a .stp file must not be launchable in a slicer"
        );
    }
}

#[cfg(test)]
mod open_many_tests {
    use super::*;

    /// A catalog with `n` real model files and one registered slicer (this test binary, which exists and is
    /// executable). Returns the connection, the file ids, the slicer id and the model paths.
    fn setup(name: &str, n: usize) -> (Connection, Vec<String>, String, Vec<String>) {
        let dir = unique_test_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = db::connect_in_memory().unwrap();
        let mut ids = Vec::new();
        let mut paths = Vec::new();
        for i in 0..n {
            let path = dir.join(format!("part-{i}.3mf"));
            std::fs::write(&path, b"CONTENT").unwrap();
            let path = path.to_string_lossy().to_string();
            ids.push(
                db::test_insert_minimal_file(&conn, &path, None)
                    .unwrap()
                    .to_string(),
            );
            paths.push(path);
        }
        let slicer = register_slicer_with_conn(
            &conn,
            "Test Slicer".into(),
            std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .to_string(),
        )
        .unwrap();
        (conn, ids, slicer.id, paths)
    }

    /// Resolution only; the slicer is never started.
    fn resolve(conn: &Connection, ids: &[String], slicer: &str) -> CmdResult<ResolvedManyLaunch> {
        resolve_registered_slicer_and_models(conn, ids, slicer)
    }

    /// The seam: collects the argument lists instead of starting a process.
    fn run(
        resolved: &ResolvedManyLaunch,
        confirmed: bool,
    ) -> (CmdResult<OpenManyOutcome>, Vec<(String, Vec<String>)>) {
        let mut starts = Vec::new();
        let outcome = open_many_with(resolved, confirmed, |exe, args| {
            starts.push((exe.to_string(), args.to_vec()));
            Ok(())
        });
        (outcome, starts)
    }

    fn launch(exe: &str, paths: &[&str]) -> ResolvedManyLaunch {
        ResolvedManyLaunch {
            executable_path: exe.into(),
            model_paths: paths.iter().map(|p| p.to_string()).collect(),
        }
    }

    #[test]
    fn slicers_documented_to_take_several_files_get_one_start() {
        for exe in [
            "/usr/bin/bambu-studio",
            "/opt/bambustudio-bin/bin/bambu-studio",
            "C:\\Program Files\\Bambu Studio\\bambu-studio.exe",
            "/usr/bin/orca-slicer",
            "/home/u/OrcaSlicer_Linux_AppImage_V2.3.0.AppImage",
            "/usr/bin/prusa-slicer",
            "C:\\Program Files\\Prusa3D\\PrusaSlicer\\prusa-slicer-console.exe",
            "/usr/bin/superslicer",
            "/usr/bin/cura",
            "C:\\Program Files\\UltiMaker Cura 5.9.0\\UltiMaker-Cura.exe",
        ] {
            assert_eq!(many_mode_for(exe), ManyMode::OneStart, "{exe}");
        }
    }

    #[test]
    fn unknown_and_undocumented_slicers_get_one_start_per_file() {
        for exe in [
            "/usr/bin/CrealityPrint",
            "C:\\Program Files\\Creality\\Creality Print 7.0\\CrealityPrint.exe",
            "/home/u/my-own-slicer",
            "/usr/bin/curaengine",
            "",
        ] {
            assert_eq!(many_mode_for(exe), ManyMode::EachFile, "{exe:?}");
        }
    }

    #[test]
    fn one_start_carries_every_file_in_order_as_arguments() {
        let (outcome, starts) = run(
            &launch(
                "/usr/bin/orca-slicer",
                &["/a/1.3mf", "/a/2.stl", "/a/3.3mf"],
            ),
            false,
        );
        assert_eq!(
            outcome.unwrap(),
            OpenManyOutcome {
                started: 1,
                needs_confirmation: false,
                one_start: true
            }
        );
        assert_eq!(
            starts,
            vec![(
                "/usr/bin/orca-slicer".to_string(),
                vec![
                    "/a/1.3mf".to_string(),
                    "/a/2.stl".to_string(),
                    "/a/3.3mf".to_string()
                ]
            )]
        );
    }

    #[test]
    fn the_fallback_starts_once_per_file_in_order() {
        let (outcome, starts) = run(
            &launch("/usr/bin/CrealityPrint", &["/a/1.3mf", "/a/2.3mf"]),
            false,
        );
        assert_eq!(
            outcome.unwrap(),
            OpenManyOutcome {
                started: 2,
                needs_confirmation: false,
                one_start: false
            }
        );
        assert_eq!(
            starts,
            vec![
                (
                    "/usr/bin/CrealityPrint".to_string(),
                    vec!["/a/1.3mf".to_string()]
                ),
                (
                    "/usr/bin/CrealityPrint".to_string(),
                    vec!["/a/2.3mf".to_string()]
                ),
            ]
        );
    }

    #[test]
    fn the_fallback_asks_first_above_the_limit_and_starts_nothing() {
        let paths: Vec<String> = (0..=SLICER_CONFIRM_ABOVE)
            .map(|i| format!("/a/{i}.3mf"))
            .collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let resolved = launch("/usr/bin/CrealityPrint", &refs);
        let (outcome, starts) = run(&resolved, false);
        assert_eq!(
            outcome.unwrap(),
            OpenManyOutcome {
                started: 0,
                needs_confirmation: true,
                one_start: false
            }
        );
        assert!(
            starts.is_empty(),
            "nothing may start before the user confirms"
        );
        let (confirmed, starts) = run(&resolved, true);
        assert_eq!(confirmed.unwrap().started, paths.len());
        assert_eq!(starts.len(), paths.len());
    }

    #[test]
    fn the_fallback_needs_no_confirmation_up_to_the_limit() {
        let paths: Vec<String> = (0..SLICER_CONFIRM_ABOVE)
            .map(|i| format!("/a/{i}.3mf"))
            .collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let (outcome, starts) = run(&launch("/usr/bin/CrealityPrint", &refs), false);
        assert!(!outcome.unwrap().needs_confirmation);
        assert_eq!(starts.len(), SLICER_CONFIRM_ABOVE);
    }

    #[test]
    fn a_single_start_asks_above_the_limit_too_and_starts_nothing() {
        let paths: Vec<String> = (0..=SLICER_CONFIRM_ABOVE)
            .map(|i| format!("/a/{i}.3mf"))
            .collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let resolved = launch("/usr/bin/bambu-studio", &refs);
        let (outcome, starts) = run(&resolved, false);
        assert_eq!(
            outcome.unwrap(),
            OpenManyOutcome {
                started: 0,
                needs_confirmation: true,
                one_start: true
            }
        );
        assert!(
            starts.is_empty(),
            "nothing may start before the user confirms"
        );
        let (confirmed, starts) = run(&resolved, true);
        assert_eq!(confirmed.unwrap().started, 1);
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].1.len(), paths.len());
    }

    #[test]
    fn a_single_start_needs_no_confirmation_up_to_the_limit() {
        let paths: Vec<String> = (0..SLICER_CONFIRM_ABOVE)
            .map(|i| format!("/a/{i}.3mf"))
            .collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let (outcome, starts) = run(&launch("/usr/bin/bambu-studio", &refs), false);
        assert!(!outcome.unwrap().needs_confirmation);
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].1.len(), SLICER_CONFIRM_ABOVE);
    }

    #[test]
    fn a_failing_start_is_reported() {
        let resolved = launch("/usr/bin/CrealityPrint", &["/a/1.3mf", "/a/2.3mf"]);
        let outcome = open_many_with(&resolved, false, |_, _| Err("boom".to_string().into()));
        assert!(outcome.is_err());
    }

    #[test]
    fn several_registered_files_resolve_to_their_paths_in_order() {
        let (conn, ids, slicer, paths) = setup("open_many_resolve", 3);
        let resolved = resolve(&conn, &ids, &slicer).unwrap();
        assert_eq!(resolved.model_paths, paths);
        assert_eq!(
            resolved.executable_path,
            std::env::current_exe().unwrap().to_string_lossy()
        );
    }

    fn code_of(result: CmdResult<ResolvedManyLaunch>) -> String {
        result.err().expect("must fail").message
    }

    #[test]
    fn an_empty_list_is_rejected() {
        let (conn, _, slicer, _) = setup("open_many_empty", 1);
        assert_eq!(code_of(resolve(&conn, &[], &slicer)), "slicerOpenEmpty");
    }

    #[test]
    fn a_duplicate_id_is_rejected() {
        let (conn, ids, slicer, _) = setup("open_many_dup", 2);
        let list = vec![ids[0].clone(), ids[1].clone(), ids[0].clone()];
        assert_eq!(
            code_of(resolve(&conn, &list, &slicer)),
            "slicerOpenDuplicate"
        );
    }

    #[test]
    fn more_than_the_limit_is_rejected_with_the_limit_as_parameter() {
        let (conn, ids, slicer, _) = setup("open_many_limit", 1);
        let list: Vec<String> = (0..=SLICER_OPEN_MAX_FILES)
            .map(|i| (i + 1000).to_string())
            .collect();
        let err = resolve(&conn, &list, &slicer).err().unwrap();
        assert_eq!(err.message, "slicerOpenTooMany");
        assert_eq!(err.params, vec![SLICER_OPEN_MAX_FILES.to_string()]);
        // Exactly the limit is not "too many" (it fails later, on the unknown ids).
        let at_limit: Vec<String> = (0..SLICER_OPEN_MAX_FILES)
            .map(|i| (i + 1000).to_string())
            .collect();
        assert_ne!(
            code_of(resolve(&conn, &at_limit, &slicer)),
            "slicerOpenTooMany"
        );
        let _ = ids;
    }

    #[test]
    fn an_unknown_slicer_is_rejected() {
        let (conn, ids, _, _) = setup("open_many_slicer", 2);
        assert!(resolve(&conn, &ids, "99999").is_err());
        assert!(resolve(&conn, &ids, "not-a-number").is_err());
    }

    #[test]
    fn a_missing_file_fails_the_whole_call_with_the_expected_code() {
        let (conn, ids, slicer, paths) = setup("open_many_missing", 3);
        std::fs::remove_file(&paths[1]).unwrap();
        let err = resolve(&conn, &ids, &slicer).err().unwrap();
        assert_eq!(err.message, "modelFileNotFound");
        assert!(err.expected);
    }

    #[test]
    fn an_unknown_file_id_and_a_bad_id_are_rejected() {
        let (conn, ids, slicer, _) = setup("open_many_ids", 1);
        assert!(resolve(&conn, &[ids[0].clone(), "424242".into()], &slicer).is_err());
        assert!(resolve(&conn, &["abc".into()], &slicer).is_err());
    }

    #[test]
    fn an_unsliceable_file_in_the_list_fails_the_whole_call() {
        let (conn, mut ids, slicer, paths) = setup("open_many_ext", 1);
        let step = std::path::Path::new(&paths[0]).with_file_name("shape.step");
        std::fs::write(&step, b"x").unwrap();
        ids.push(
            db::test_insert_minimal_file(&conn, &step.to_string_lossy(), None)
                .unwrap()
                .to_string(),
        );
        assert!(resolve(&conn, &ids, &slicer).is_err());
    }

    #[test]
    fn a_slicer_that_is_gone_fails_before_any_file_is_looked_at() {
        let (conn, ids, _, _) = setup("open_many_gone", 1);
        let gone =
            db::insert_registered_slicer(&conn, "Gone", "/does/not/exist/slicer", false).unwrap();
        let err = resolve(&conn, &ids, &gone.to_string()).err().unwrap();
        assert_eq!(err.message, "slicerExeNotFound");
    }
}
