//! Tauri commands of the "Split model" window: cut a catalog model along planes
//! with the installed engine, then save the parts to the catalog or export them.
//!
//! The interface never sends a path. It names the model by its catalog id and
//! the result by a session id; every file of a session lives in a folder of the
//! app's cache that only this module creates and deletes. The engine reads the
//! model itself (STL, OBJ, 3MF) or one STL made from another format and writes the parts into an
//! empty sub-folder, so it never sees or touches the catalog.
use super::addons::{client_options, engine_error, engine_program, log_engine_failure};
use super::runtime_environment::RuntimeEnvironment;
use super::*;
use katalog_core::error_code::ErrorCode;
use katalog_core::stl::{self, StlFormat};
use splitter_protocol::client::{ClientError, EngineClient, RequestOptions};
use splitter_protocol::{CutPartInfo, CutPlane, CutPlaneArgs, CutPlaneResult, MAX_PLANES};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::Manager;

mod ops;
#[cfg(test)]
mod tests;
mod threemf_out;

/// A cut of a large model may take minutes; the engine reports progress meanwhile
/// and the user can cancel at any time.
const CUT_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Older sessions are deleted when a new one starts (the user can only look at one).
const KEEP_SESSIONS: usize = 2;

struct Session {
    dir: PathBuf,
    file_id: i64,
    parts: Vec<CutPartInfo>,
}

#[derive(Default)]
pub struct SplitterState {
    running: AtomicBool,
    cancel: Arc<AtomicBool>,
    sessions: Mutex<Vec<(String, Session)>>,
    counter: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitProgress {
    /// `prepare` (the catalog writes the engine's input), then the engine's
    /// stages `read`, `cut`, `write`.
    pub stage: String,
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPartDto {
    pub index: usize,
    /// Stable id of the part within the run; with `file` it names the part for later operations.
    pub part_id: Option<String>,
    pub object_id: Option<u32>,
    /// Engine file of this part (several parts of a multi-object project can share one).
    pub file: String,
    /// Cut faces with their numbering and the matching face on the neighbour part.
    pub caps: Vec<splitter_protocol::CapInfo>,
    pub triangles: u64,
    pub volume_mm3: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub sides: Vec<i8>,
    pub watertight: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitResultDto {
    pub session_id: String,
    pub parts: Vec<SplitPartDto>,
    pub backend: String,
    pub exact: bool,
    pub capped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartFormat {
    Stl,
    #[serde(rename = "3mf")]
    ThreeMf,
}

impl PartFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::ThreeMf => "3mf",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPartsDto {
    /// Folder the files were written to.
    pub folder: String,
    pub file_names: Vec<String>,
    /// Catalog ids of the new models (empty for an export).
    pub file_ids: Vec<String>,
    /// The bundle that now holds the original and its parts, if one could be made.
    pub bundle_id: Option<String>,
    /// Why the parts could not be linked to the original (error code), when linking was asked for.
    pub bundle_error: Option<String>,
    pub imported: Option<ImportResultDto>,
}

/// Maps an engine failure to a registered code. Errors the engine reports itself
/// carry the key of their own text, so the interface can name the exact reason.
fn split_error(client: Option<&EngineClient>, error: ClientError) -> CmdError {
    match error {
        ClientError::Cancelled => CmdError::expected("cancelled"),
        ClientError::Engine(e) => {
            log::info!(target: "splitter", "Modell-Splitter meldet {} ({})", e.code.as_str(), e.detail.as_deref().unwrap_or("-"));
            let key = match e.detail.as_deref() {
                Some("rim_face_too_small") => "splitterErrRimFaceTooSmall".to_string(),
                Some("rim_depth_collision") => "splitterErrRimDepth".to_string(),
                Some("connector_face_too_small") => "splitterErrConnectorFaceTooSmall".to_string(),
                Some("connector_collision") => "splitterErrConnectorCollision".to_string(),
                Some("connector_placement_blocked") => "splitterErrConnectorPlacement".to_string(),
                _ => e.message_key.to_string(),
            };
            CmdError::coded_with(ErrorCode::SplitterFailed, [key])
        }
        other => {
            log_engine_failure(
                &other,
                &client.map(EngineClient::stderr_tail).unwrap_or_default(),
            );
            CmdError::from(engine_error(&other))
        }
    }
}

fn sessions_root<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> CmdResult<PathBuf> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("splitter"))
}

impl SplitterState {
    fn new_session_id(&self) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!(
            "{:x}-{:x}-{:x}",
            std::process::id(),
            nanos,
            self.counter.fetch_add(1, Ordering::Relaxed)
        )
    }

    fn store(&self, id: String, session: Session) {
        let Ok(mut sessions) = self.sessions.lock() else {
            return;
        };
        sessions.push((id, session));
        while sessions.len() > KEEP_SESSIONS {
            let (_, old) = sessions.remove(0);
            let _ = std::fs::remove_dir_all(&old.dir);
        }
    }

    fn with_session<T>(&self, id: &str, f: impl FnOnce(&Session) -> CmdResult<T>) -> CmdResult<T> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| CmdError::coded(ErrorCode::SplitterSessionGone))?;
        let session = sessions
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, s)| s)
            .ok_or_else(|| CmdError::coded(ErrorCode::SplitterSessionGone))?;
        f(session)
    }

    fn discard(&self, id: &str) {
        let Ok(mut sessions) = self.sessions.lock() else {
            return;
        };
        if let Some(position) = sessions.iter().position(|(key, _)| key == id) {
            let (_, session) = sessions.remove(position);
            let _ = std::fs::remove_dir_all(&session.dir);
        }
    }
}

/// Clears the "running" flag however the cut ends.
struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(wanted))
}

/// The file the engine reads: STL, OBJ and 3MF as they are (the engine keeps the
/// paint and project data of a 3MF), every other format as a STL the catalog
/// writes from its own reader (the same geometry the preview shows).
pub(crate) fn engine_input(source: &Path, session_dir: &Path) -> CmdResult<PathBuf> {
    if ["stl", "3mf", "obj"]
        .iter()
        .any(|e| has_extension(source, e))
    {
        return Ok(source.to_path_buf());
    }
    let meshes = super::stl_export::load_meshes(source)?;
    let refs: Vec<&RenderMesh> = meshes.iter().filter(|m| !m.indices.is_empty()).collect();
    if refs.is_empty() {
        return Err(CmdError::coded(ErrorCode::StlNothingToExport));
    }
    let target = session_dir.join("input.stl");
    stl::write_stl_file_new_as(&target, Some(source), &refs, StlFormat::Binary).map_err(|e| {
        log::warn!(target: "splitter", "input for the engine not written: {e}");
        CmdError::coded(ErrorCode::SplitterSourceUnreadable)
    })?;
    Ok(target)
}

fn check_planes(planes: &[CutPlane]) -> CmdResult<()> {
    if planes.is_empty()
        || planes.len() > MAX_PLANES
        || planes.iter().any(|p| p.normalized().is_none())
    {
        return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
    }
    Ok(())
}

/// Everything of a cut that needs no Tauri: prepare the input in `work_dir`,
/// start the engine, cut, and check what it wrote.
pub(crate) fn run_cut(
    program: &Path,
    source: &Path,
    work_dir: &Path,
    planes: Vec<CutPlane>,
    cap: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(SplitProgress),
) -> CmdResult<CutPlaneResult> {
    run_cut_figures(
        program,
        source,
        work_dir,
        planes,
        cap,
        &[],
        cancel,
        progress,
    )
}

/// [`run_cut`] on the figures `object_ids` of the model only (none: the whole model).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_cut_figures(
    program: &Path,
    source: &Path,
    work_dir: &Path,
    planes: Vec<CutPlane>,
    cap: bool,
    object_ids: &[u32],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(SplitProgress),
) -> CmdResult<CutPlaneResult> {
    let out = work_dir.join("out");
    std::fs::create_dir_all(&out).map_err(|e| {
        CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())])
    })?;
    progress(SplitProgress {
        stage: "prepare".into(),
        done: 0,
        total: None,
    });
    let input = engine_input(source, work_dir)?;
    let input = ops::input_for_figures(program, &input, work_dir, object_ids, cancel, progress)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(CmdError::expected("cancelled"));
    }
    let mut client =
        EngineClient::spawn(program, &client_options()).map_err(|e| split_error(None, e))?;
    let args = CutPlaneArgs {
        input: input.to_string_lossy().into_owned(),
        output_dir: out.to_string_lossy().into_owned(),
        planes,
        cap,
        separate_pieces: false,
        // 3MF parts even from an STL: connectors need the project form, and an STL export converts back.
        output_format: Some(splitter_protocol::OutputFormat::ThreeMf),
    };
    let mut forward = |p: &splitter_protocol::Progress| {
        progress(SplitProgress {
            stage: p.stage.clone(),
            done: p.done,
            total: p.total,
        })
    };
    let options = RequestOptions {
        timeout: CUT_TIMEOUT,
        cancel: Some(cancel),
        on_progress: Some(&mut forward),
    };
    let answer = client.request(
        splitter_protocol::cmd::CUT_PLANE,
        serde_json::to_value(&args).map_err(|e| e.to_string())?,
        options,
    );
    let answer = match answer {
        Ok(value) => value,
        Err(e) => return Err(split_error(Some(&client), e)),
    };
    let _ = client.shutdown(Duration::from_secs(3));
    let result: CutPlaneResult = serde_json::from_value(answer)
        .map_err(|_| split_error(None, ClientError::Protocol("cut_plane".into())))?;
    // The engine names files; accept only plain names of files it really wrote.
    for part in &result.parts {
        let name = Path::new(&part.file);
        if name.components().count() != 1 || name.file_name().is_none() || !out.join(name).is_file()
        {
            return Err(split_error(None, ClientError::Protocol("part file".into())));
        }
    }
    Ok(result)
}

/// Cuts the model `file_id` along `planes` (model coordinates, mm) and keeps the
/// parts in a new session until they are saved or discarded.
#[tauri::command]
// Tauri hands every command argument over as its own parameter.
#[allow(clippy::too_many_arguments)]
pub async fn splitter_cut_plane(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    environment: State<'_, RuntimeEnvironment>,
    file_id: String,
    planes: Vec<CutPlane>,
    cap: Option<bool>,
    object_ids: Option<Vec<u32>>,
    on_progress: Channel<SplitProgress>,
) -> CmdResult<SplitResultDto> {
    check_planes(&planes)?;
    let object_ids = ops::figure_ids(object_ids)?;
    let id: i64 = file_id
        .parse()
        .map_err(|_| CmdError::coded(ErrorCode::InvalidCatalogId))?;
    let source = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        PathBuf::from(file.current_path())
    };
    if !source.is_file() {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [source.to_string_lossy()],
        ));
    }
    let program = engine_program(&environment)?;
    if splitter.running.swap(true, Ordering::SeqCst) {
        return Err(CmdError::coded(ErrorCode::SplitterBusy));
    }
    let guard = RunningGuard(&splitter.running);
    splitter.cancel.store(false, Ordering::SeqCst);
    let session_id = splitter.new_session_id();
    let dir = sessions_root(&app)?.join(&session_id);
    let cancel = Arc::clone(&splitter.cancel);
    let cap = cap.unwrap_or(true);
    let work_dir = dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run_cut_figures(
            &program,
            &source,
            &work_dir,
            planes,
            cap,
            &object_ids,
            &cancel,
            &mut |p| {
                let _ = on_progress.send(p);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    drop(guard);
    let result = match result {
        Ok(result) => result,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
    };
    log::info!(target: "splitter", "Modell geteilt: {} Teile ({}, exakt: {})", result.parts.len(), result.backend, result.exact);
    let dto = SplitResultDto {
        session_id: session_id.clone(),
        parts: result
            .parts
            .iter()
            .enumerate()
            .map(|(index, p)| SplitPartDto {
                index,
                part_id: p.part_id.clone(),
                object_id: p.object_id,
                file: p.file.clone(),
                caps: p.caps.clone(),
                triangles: p.triangles,
                volume_mm3: p.volume_mm3,
                bbox_min: p.bbox_min,
                bbox_max: p.bbox_max,
                sides: p.sides.clone(),
                watertight: p.watertight,
            })
            .collect(),
        backend: result.backend,
        exact: result.exact,
        capped: result.capped,
    };
    splitter.store(
        session_id,
        Session {
            dir,
            file_id: id,
            parts: result.parts,
        },
    );
    Ok(dto)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitRunDto {
    /// The session that holds the output files; none for read-only operations.
    pub session_id: Option<String>,
    /// The engine's answer, as the operation documents it.
    pub result: serde_json::Value,
    /// Plain names of the output files, in the order the save and export commands index them.
    pub files: Vec<String>,
    /// What the interface lists per output file (same order as `files`).
    pub file_info: Vec<RunFileInfo>,
}

/// Measured from the written file itself, so every operation lists its results alike.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunFileInfo {
    pub file: String,
    pub triangles: u64,
    pub size_mm: [f64; 3],
}

pub(crate) fn run_file_info(dir: &Path, file: &str) -> RunFileInfo {
    let mut info = RunFileInfo {
        file: file.to_string(),
        ..Default::default()
    };
    let Ok(meshes) = katalog_core::read::load_render_meshes(&dir.join("out").join(file)) else {
        return info;
    };
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for mesh in meshes.iter().filter(|m| !m.indices.is_empty()) {
        info.triangles += mesh.indices.len() as u64;
        for p in &mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    if info.triangles > 0 {
        info.size_mm = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]));
    }
    info
}

/// Runs one engine operation on the model `file_id` (colour split, fit to printer,
/// repair, connectors, analyses; see `ops::operation`). The interface passes the
/// operation's arguments without any path: `session:<id>/<file>` names files of an
/// earlier session, `printerId` a catalog printer.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn splitter_run(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    environment: State<'_, RuntimeEnvironment>,
    file_id: String,
    op: String,
    args: serde_json::Value,
    object_ids: Option<Vec<u32>>,
    on_progress: Channel<SplitProgress>,
) -> CmdResult<SplitRunDto> {
    let (command, output) =
        ops::operation(&op).ok_or_else(|| CmdError::coded(ErrorCode::ReqInvalidArguments))?;
    let object_ids = ops::figure_ids(object_ids)?;
    // Figures limit the opened model only, never files of an earlier result the window names.
    let names_input = args.get("input").is_some();
    let id: i64 = file_id
        .parse()
        .map_err(|_| CmdError::coded(ErrorCode::InvalidCatalogId))?;
    let (source, mut args) = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        let mut args = args;
        if let Some(printer_id) = args
            .get("printerId")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
        {
            let mut spec = ops::printer_spec(&conn, &printer_id)?;
            // The free margin the interface asks for replaces the planner's default.
            if let Some(margin) = args.get("marginMm").and_then(|v| v.as_f64()) {
                spec["margin"] = serde_json::json!(margin);
            }
            if let Some(map) = args.as_object_mut() {
                map.remove("marginMm");
                map.remove("printerId");
                map.insert("printer".into(), spec);
            }
        }
        (PathBuf::from(file.current_path()), args)
    };
    if !source.is_file() {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [source.to_string_lossy()],
        ));
    }
    let root = sessions_root(&app)?;
    ops::resolve_session_paths(&mut args, &root)?;
    let program = engine_program(&environment)?;
    if splitter.running.swap(true, Ordering::SeqCst) {
        return Err(CmdError::coded(ErrorCode::SplitterBusy));
    }
    let guard = RunningGuard(&splitter.running);
    splitter.cancel.store(false, Ordering::SeqCst);
    let session_id = splitter.new_session_id();
    let dir = root.join(&session_id);
    let out = dir.join("out");
    let cancel = Arc::clone(&splitter.cancel);
    let work_dir = dir.clone();
    let run_out = out.clone();
    let result = tauri::async_runtime::spawn_blocking(
        move || -> CmdResult<(serde_json::Value, Vec<String>)> {
            std::fs::create_dir_all(&run_out).map_err(|e| {
                CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())])
            })?;
            // The connector requests name their session files themselves.
            let input = if [
                splitter_protocol::cmd::ADD_CONNECTORS,
                splitter_protocol::cmd::PLAN_CONNECTORS,
            ]
            .contains(&command)
            {
                None
            } else {
                let input = engine_input(&source, &work_dir)?;
                let figures: &[u32] = if names_input { &[] } else { &object_ids };
                Some(ops::input_for_figures(
                    &program,
                    &input,
                    &work_dir,
                    figures,
                    &cancel,
                    &mut |p| {
                        let _ = on_progress.send(p);
                    },
                )?)
            };
            let args = ops::engine_args(args, output, input.as_deref(), &run_out, "painted.3mf")?;
            let answer = ops::run_request(&program, command, args, &cancel, &mut |p| {
                let _ = on_progress.send(p);
            })?;
            let files = if output == ops::Output::None {
                Vec::new()
            } else {
                ops::output_files(&run_out)?
            };
            Ok((answer, files))
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    drop(guard);
    let (answer, files) = match result {
        Ok(done) => done,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
    };
    if files.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return Ok(SplitRunDto {
            session_id: None,
            result: answer,
            files,
            file_info: Vec::new(),
        });
    }
    let parts = files
        .iter()
        .map(|file| CutPartInfo {
            part_id: None,
            object_id: None,
            caps: Vec::new(),
            file: file.clone(),
            triangles: 0,
            volume_mm3: 0.0,
            bbox_min: [0.0; 3],
            bbox_max: [0.0; 3],
            sides: Vec::new(),
            watertight: false,
        })
        .collect();
    log::info!(target: "splitter", "{op}: {} Dateien", files.len());
    let dir_for_info = dir.clone();
    splitter.store(
        session_id.clone(),
        Session {
            dir,
            file_id: id,
            parts,
        },
    );
    let file_info = files
        .iter()
        .map(|f| run_file_info(&dir_for_info, f))
        .collect();
    Ok(SplitRunDto {
        session_id: Some(session_id),
        result: answer,
        files,
        file_info,
    })
}

/// The figures (build objects) of the model `file_id` as the engine names them, for choosing which
/// of them the window works on. Empty for formats other than 3MF (one figure, nothing to choose)
/// and for an engine that cannot limit an operation to figures.
#[tauri::command]
pub async fn splitter_list_objects(
    state: State<'_, AppState>,
    environment: State<'_, RuntimeEnvironment>,
    file_id: String,
) -> CmdResult<Vec<splitter_protocol::ObjectInfo>> {
    let id: i64 = file_id
        .parse()
        .map_err(|_| CmdError::coded(ErrorCode::InvalidCatalogId))?;
    let source = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        PathBuf::from(file.current_path())
    };
    if !has_extension(&source, "3mf") {
        return Ok(Vec::new());
    }
    if !source.is_file() {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [source.to_string_lossy()],
        ));
    }
    let program = engine_program(&environment)?;
    // Read-only and independent of a running cut: it neither takes nor cancels the busy flag.
    tauri::async_runtime::spawn_blocking(move || {
        ops::list_figures(&program, &source, &AtomicBool::new(false))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn splitter_cancel(splitter: State<'_, SplitterState>) {
    splitter.cancel.store(true, Ordering::SeqCst);
}

/// Deletes the files of a session the user closed without saving.
/// Geometry of one file of a session, in the format of `get_model_geometry`, so the window can
/// show what a run produced before anything is saved. Only files the session itself lists.
/// `budget` is this file's share of the view's triangles: larger parts come simplified (the header
/// says so), so a cut of a large model can be looked at as a whole.
#[tauri::command]
pub async fn splitter_session_geometry(
    splitter: State<'_, SplitterState>,
    session_id: String,
    file: String,
    budget: Option<usize>,
) -> CmdResult<tauri::ipc::Response> {
    let path = splitter.with_session(&session_id, |s| {
        if !s.parts.iter().any(|p| p.file == file) {
            return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
        }
        Ok(s.dir.join("out").join(&file))
    })?;
    let budget = view_budget(budget);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        super::files::splitter_geometry_bytes_for_path(&path, budget)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// The window's share, never more than the whole view and never zero.
fn view_budget(requested: Option<usize>) -> usize {
    let whole = katalog_core::read::SPLITTER_PREVIEW_TRIANGLES;
    requested.unwrap_or(whole).clamp(1_000, whole)
}

/// The model to split, for the splitter's view: in the format of `get_model_geometry`, but a model
/// above the view's budget comes simplified instead of being refused. The cut reads the original.
#[tauri::command]
pub async fn splitter_model_geometry(
    state: State<'_, AppState>,
    file_id: String,
) -> CmdResult<tauri::ipc::Response> {
    let source = {
        let conn = lock_db(&state)?;
        katalog_core::read::load_geometry_source(&conn, &file_id)?
    };
    let budget = view_budget(None);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        super::files::splitter_geometry_bytes_for_path(&source.path, budget)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn splitter_discard(splitter: State<'_, SplitterState>, session_id: String) {
    splitter.discard(&session_id);
}

/// Base of the part file names: the name the user typed, made safe as one file
/// name on every system, or the original's file name without extension.
pub(crate) fn base_name(typed: Option<&str>, source: &Path) -> String {
    let cleaned: String = typed
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(120)
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim().to_string();
    if !cleaned.is_empty() && cleaned != "." && cleaned != ".." {
        return cleaned;
    }
    source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into())
}

/// `<stem>_Teil01.ext`, ... for `count` parts; when one of these names is taken in
/// `folder`, the next free `<stem>-2_Teil01.ext` series, so parts never replace a file.
pub(crate) fn part_names(
    folder: &Path,
    stem: &str,
    count: usize,
    extension: &str,
) -> Option<Vec<String>> {
    // The stem is the name the user typed; keep it a valid file name on every system
    // (Windows refuses `<>:"|?*` and trailing dots or spaces).
    let stem = katalog_core::archive::safe_folder_name(stem);
    let stem = if stem.is_empty() {
        "Teile"
    } else {
        stem.as_str()
    };
    let width = count.to_string().len().max(2);
    (1..=99).find_map(|series| {
        let base = if series == 1 {
            stem.to_string()
        } else {
            format!("{stem}-{series}")
        };
        let names: Vec<String> = (1..=count)
            .map(|n| format!("{base}_Teil{n:0width$}.{extension}"))
            .collect();
        names
            .iter()
            .all(|n| std::fs::symlink_metadata(folder.join(n)).is_err())
            .then_some(names)
    })
}

/// Writes the chosen parts of a session into `folder` as new files. Several parts
/// of a multi-object project can live in one engine file; each file is written once.
pub(crate) fn write_parts(
    session_dir: &Path,
    parts: &[&CutPartInfo],
    folder: &Path,
    stem: &str,
    format: PartFormat,
) -> CmdResult<Vec<PathBuf>> {
    let mut seen = std::collections::HashSet::new();
    let files: Vec<&str> = parts
        .iter()
        .map(|p| p.file.as_str())
        .filter(|f| seen.insert(*f))
        .collect();
    let names = part_names(folder, stem, files.len(), format.extension())
        .ok_or_else(|| CmdError::coded(ErrorCode::SplitterTargetTaken))?;
    let mut written = Vec::with_capacity(files.len());
    let fail = |written: &[PathBuf], e: std::io::Error| {
        // Leave nothing half done behind in the user's folder.
        for path in written {
            let _ = std::fs::remove_file(path);
        }
        CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())])
    };
    for (file, name) in files.into_iter().zip(names) {
        let source = session_dir.join("out").join(file);
        let target = folder.join(name);
        let engine_is_3mf = has_extension(&source, "3mf");
        let result = match (format, engine_is_3mf) {
            // The engine's file already has the wanted format: copy it as it is.
            (PartFormat::Stl, false) | (PartFormat::ThreeMf, true) => std::fs::File::open(&source)
                .and_then(|mut input| {
                    let mut output = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)?;
                    std::io::copy(&mut input, &mut output).map(|_| ())
                }),
            (PartFormat::ThreeMf, false) => threemf_out::write_part_3mf(&source, &target, stem),
            (PartFormat::Stl, true) => katalog_core::read::load_render_meshes(&source)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.message))
                .and_then(|meshes| {
                    let refs: Vec<&RenderMesh> =
                        meshes.iter().filter(|m| !m.indices.is_empty()).collect();
                    stl::write_stl_file_new_as(&target, Some(&source), &refs, StlFormat::Binary)
                        .map(|_| ())
                        .map_err(std::io::Error::other)
                }),
        };
        if let Err(e) = result {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                let _ = std::fs::remove_file(&target);
            }
            return Err(fail(&written, e));
        }
        written.push(target);
    }
    Ok(written)
}

fn selected_parts<'a>(session: &'a Session, indices: &[usize]) -> CmdResult<Vec<&'a CutPartInfo>> {
    if indices.is_empty() {
        return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
    }
    indices
        .iter()
        .map(|&i| {
            session
                .parts
                .get(i)
                .ok_or_else(|| CmdError::coded(ErrorCode::ReqInvalidArguments))
        })
        .collect()
}

/// Saves parts of a session as new catalog models next to the original, and
/// groups the original with them as a "parts" bundle (or adds them to the bundle
/// the original already belongs to). The original file is not changed.
#[tauri::command]
// Tauri hands every command argument over as its own parameter.
#[allow(clippy::too_many_arguments)]
pub async fn splitter_save_to_catalog(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    session_id: String,
    indices: Vec<usize>,
    format: PartFormat,
    link_original: Option<bool>,
    name: Option<String>,
) -> CmdResult<SavedPartsDto> {
    let (session_dir, file_id, parts) = splitter.with_session(&session_id, |s| {
        Ok((
            s.dir.clone(),
            s.file_id,
            selected_parts(s, &indices)?
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
        ))
    })?;
    let (source, display) = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, file_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        (PathBuf::from(file.current_path()), file.name.clone())
    };
    let folder = source
        .parent()
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            CmdError::coded_with(ErrorCode::FileMissingOnDisk, [source.to_string_lossy()])
        })?;
    reject_if_sensitive_path(&folder, &state.sensitive_dirs)?;
    let stem = base_name(name.as_deref(), &source);
    if link_original.unwrap_or(true) {
        let files = parts
            .iter()
            .map(|p| p.file.as_str())
            .collect::<std::collections::HashSet<_>>()
            .len();
        let conn = lock_db(&state)?;
        check_bundle_capacity(&conn, file_id, files)?;
    }
    let written = tauri::async_runtime::spawn_blocking({
        let (folder, stem) = (folder.clone(), stem.clone());
        move || {
            write_parts(
                &session_dir,
                &parts.iter().collect::<Vec<_>>(),
                &folder,
                &stem,
                format,
            )
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    // A drop without target folder catalogues the files where they are: next to the original.
    // The app wrote these files itself: register them like a drop so the import accepts them.
    state.import_jobs.observe_drop(&written);
    let imported = super::legacy_models(
        app.clone(),
        ImportSource::Dropped,
        Some(written.clone()),
        None,
    )
    .await?;
    let file_ids: Vec<String> = imported.imported.iter().map(|m| m.id.clone()).collect();
    let (bundle_id, bundle_error) = if link_original.unwrap_or(true) && !file_ids.is_empty() {
        let conn = lock_db(&state)?;
        match link_parts(&conn, file_id, &display, &file_ids) {
            Ok(id) => (Some(id), None),
            // The parts are saved; the interface tells the user the link is missing and why.
            Err(e) => (None, Some(e.message)),
        }
    } else {
        (None, None)
    };
    log::info!(target: "splitter", "{} Teile im Katalog gespeichert", file_ids.len());
    Ok(SavedPartsDto {
        folder: folder.to_string_lossy().into_owned(),
        file_names: written
            .iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect(),
        file_ids,
        bundle_id,
        bundle_error,
        imported: Some(imported),
    })
}

/// Puts the new parts into the original's bundle, or makes a new "parts" bundle
/// of the original and its parts. A failure (bundle full, ...) only costs the link.
pub(crate) fn link_parts(
    conn: &Connection,
    original: i64,
    name: &str,
    parts: &[String],
) -> CmdResult<String> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT bundle_id FROM bundle_members WHERE file_id = ?1",
            [original],
            |r| r.get(0),
        )
        .ok();
    let result = match existing {
        Some(bundle) => {
            katalog_core::write::add_files_to_bundle(conn, bundle.to_string(), parts.to_vec())
                .map(|b| b.id)
        }
        None => {
            let mut members = vec![original.to_string()];
            members.extend(parts.iter().cloned());
            let stem = Path::new(name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| name.to_string());
            katalog_core::write::create_bundle_with(conn, stem, "parts".into(), members, None, None)
                .map(|b| b.id)
        }
    };
    result
        .inspect_err(|e| log::warn!(target: "splitter", "parts not linked to the original: {e}"))
        .map_err(Into::into)
}

/// Whether `adding` more files still fit into the bundle the original belongs to (or into a
/// new one, which holds the original too). Checked before anything is written, so a full
/// bundle never leaves saved parts outside it.
pub(crate) fn check_bundle_capacity(
    conn: &Connection,
    original: i64,
    adding: usize,
) -> CmdResult<()> {
    let max = katalog_core::db::bundles::MAX_BUNDLE_MEMBERS;
    let members: usize = conn
        .query_row(
            "SELECT COUNT(*) FROM bundle_members WHERE bundle_id = (SELECT bundle_id FROM bundle_members WHERE file_id = ?1)",
            [original],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n as usize)
        .unwrap_or(0)
        .max(1);
    if members + adding > max {
        return Err(CmdError::coded_with(ErrorCode::BundleTooManyFiles, [max]));
    }
    Ok(())
}

/// Exports parts of a session into a folder the user picks; nothing is added to the catalog.
#[tauri::command]
pub async fn splitter_export_parts(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    session_id: String,
    indices: Vec<usize>,
    format: PartFormat,
    name: Option<String>,
) -> CmdResult<Option<SavedPartsDto>> {
    let (session_dir, file_id, parts) = splitter.with_session(&session_id, |s| {
        Ok((
            s.dir.clone(),
            s.file_id,
            selected_parts(s, &indices)?
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
        ))
    })?;
    let source = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, file_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        PathBuf::from(file.current_path())
    };
    let start = source
        .parent()
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf);
    // async + spawn_blocking: a synchronous dialog on the main thread deadlocks GTK.
    let picked = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        move || {
            let mut dialog = app.dialog().file();
            if let Some(start) = start {
                dialog = dialog.set_directory(start);
            }
            dialog.blocking_pick_folder()
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let folder = picked.into_path().map_err(|e| e.to_string())?;
    reject_if_sensitive_path(&folder, &state.sensitive_dirs)?;
    let stem = base_name(name.as_deref(), &source);
    let written = tauri::async_runtime::spawn_blocking({
        let folder = folder.clone();
        move || {
            write_parts(
                &session_dir,
                &parts.iter().collect::<Vec<_>>(),
                &folder,
                &stem,
                format,
            )
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    log::info!(target: "splitter", "{} Teile exportiert", written.len());
    Ok(Some(SavedPartsDto {
        folder: folder.to_string_lossy().into_owned(),
        file_names: written
            .iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect(),
        file_ids: Vec::new(),
        bundle_id: None,
        bundle_error: None,
        imported: None,
    }))
}
