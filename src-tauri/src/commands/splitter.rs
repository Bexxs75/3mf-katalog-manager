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
use splitter_session::{
    AccessGate, ApprovalError, CatalogGeneration, CopyLimits, InputSnapshot, JobDir, JobGuard,
    JobRegistry, Owner, PinKind, Reservation, SessionPin, SessionStore, StoreError, StoreLimits,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::Manager;

mod ai;
mod ai_preview;
mod mcp_program;
mod memory;
mod ops;
pub use ai::*;
#[cfg(test)]
mod tests;
mod threemf_out;

/// A cut of a large model may take minutes; the engine reports progress meanwhile
/// and the user can cancel at any time.
const CUT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

struct Session {
    dir: PathBuf,
    file_id: i64,
    parts: Vec<CutPartInfo>,
    /// The catalog generation the job started in: `file_id` means this model only in that
    /// catalog. After a reset or restore the session can still be looked at, but not saved,
    /// exported or used as input any more.
    generation: u64,
}

/// Sessions, jobs and the catalog generation of the splitter (lifecycle: `splitter-session`).
/// A session stays while a job, a save or a view reads it; older unpinned sessions are evicted
/// when a new one arrives (the two newest unpinned stay, as before), and a discard of a session
/// still being read is carried out after the reader. Each job has its own cancel token.
///
/// The window holds a preview lease ([`PinKind::Preview`]) on every result it may still show or
/// use (the shown result and the source of connector variants): taken together with the commit,
/// released when the window no longer names the session ([`splitter_keep_sessions`]), discards it
/// or closes.
pub struct SplitterState {
    /// Shared with the AI bridge: closed while AI access is off, so only the window's jobs run.
    gate: AccessGate,
    jobs: JobRegistry,
    sessions: SessionStore<Session>,
    generation: CatalogGeneration,
    window_leases: Mutex<HashMap<String, SessionPin<Session>>>,
}

impl Default for SplitterState {
    fn default() -> Self {
        let gate = AccessGate::default();
        Self {
            jobs: JobRegistry::new(gate.clone()),
            gate,
            sessions: SessionStore::new(StoreLimits::default(), |session: &Session| {
                let _ = std::fs::remove_dir_all(&session.dir);
            }),
            generation: CatalogGeneration::default(),
            window_leases: Mutex::new(HashMap::new()),
        }
    }
}

/// Most sessions the window may keep leased at once (it shows one result and one source).
const MAX_WINDOW_LEASES: usize = 4;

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
    /// Sections that crossed the edge of an `onlyEnclosed` cut face and stayed uncut (0: none).
    pub skipped_sections: u32,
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

/// Import job source of the parts the splitter saves into the catalog (placed like a drop, but
/// shown as "Splitter", not "Drag & Drop", in the import banner, #198).
const SAVED_PARTS_SOURCE: ImportSource = ImportSource::Splitter;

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
    split_request_error(client, error, false)
}

fn split_request_error(client: Option<&EngineClient>, error: ClientError, layer: bool) -> CmdError {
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
                Some("invalid_color_partition")
                    if layer && e.params.get("reason").is_some_and(|r| r == "volume_mismatch") =>
                {
                    "splitterErrLayerCavities".to_string()
                }
                Some("invalid_color_partition") => "splitterErrColorPartition".to_string(),
                Some("color_mesh_open") => "splitterErrColorMeshOpen".to_string(),
                Some("color_layers_too_small") => "splitterErrColorLayersTooSmall".to_string(),
                Some("color_layer_too_many") => "splitterErrColorLayerTooMany".to_string(),
                Some("negative_volume_failed") => "splitterErrNegativeVolume".to_string(),
                Some("invalid_paint_strokes") => "splitterErrPaintStrokes".to_string(),
                Some("paint_triangle_limit") => "splitterErrPaintTooFine".to_string(),
                Some("cut_region") => "splitterErrRegionUnsupported".to_string(),
                _ => e.message_key.to_string(),
            };
            let mut params = vec![key];
            // A cut with `onlyEnclosed` that left every section uncut: the window names how many.
            if let Some(skipped) = e.params.get("skipped") {
                params.push(skipped.clone());
            }
            CmdError::coded_with(ErrorCode::SplitterFailed, params)
        }
        other => {
            let stderr = client.map(EngineClient::stderr_tail).unwrap_or_default();
            log_engine_failure(&other, &stderr);
            // A cut of a model too large for the computer's memory ends with the engine killed;
            // that is no broken installation, so it gets its own advice.
            if other.out_of_memory(&stderr) {
                return CmdError::coded(ErrorCode::SplitterOutOfMemory);
            }
            CmdError::from(engine_error(&other))
        }
    }
}

/// The splitter's working folder in the app's cache, private to the user (0700, no link; see
/// `splitter_session::workspace`). Every session, job folder and model copy lives below it, so
/// nothing of a model is readable by other users, whatever the engine's files get as their mode.
/// The first call of the app also sweeps job folders a crash left behind.
fn sessions_root<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> CmdResult<PathBuf> {
    let root = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("splitter");
    splitter_session::workspace::ensure_private_dir(&root).map_err(|e| {
        log::warn!(target: "splitter", "splitter folder not usable: {:?}", e.kind());
        write_failed(&e)
    })?;
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| sweep_jobs(&root));
    Ok(root)
}

/// Removes job folders below `root` that no running job holds (left behind by a crash).
fn sweep_jobs(root: &Path) {
    let removed = splitter_session::workspace::sweep_orphan_jobs(&root.join("jobs"));
    if removed > 0 {
        log::info!(target: "splitter", "{removed} verwaiste Auftragsordner entfernt");
    }
}

fn write_failed(e: &std::io::Error) -> CmdError {
    if let Some(code) = katalog_core::file_error::FileError::classify(e).code() {
        return CmdError::coded(code);
    }
    CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())])
}

/// A new folder of a session or step below the private root, 0700 like the root.
fn private_dir_all(path: &Path) -> CmdResult<()> {
    splitter_session::workspace::create_private_dir_all(path).map_err(|e| write_failed(&e))
}

/// What the window learns when a job's input could not be copied or fingerprinted.
fn copy_error(error: ApprovalError) -> CmdError {
    match error {
        ApprovalError::TooLarge => CmdError::coded_with(
            ErrorCode::FileTooLarge,
            [splitter_protocol::DEFAULT_MAX_FILE_BYTES.to_string()],
        ),
        ApprovalError::Cancelled => CmdError::expected("cancelled"),
        _ => CmdError::coded(ErrorCode::SplitterSourceUnreadable),
    }
}

fn store_error(error: StoreError) -> CmdError {
    match error {
        StoreError::Gone => CmdError::coded(ErrorCode::SplitterSessionGone),
        StoreError::AllPinned => CmdError::coded(ErrorCode::SplitterSessionsPinned),
        StoreError::NoRandomness => CmdError::from(error.to_string()),
    }
}

impl SplitterState {
    /// A random name for a temporary folder below the sessions folder.
    fn new_session_id(&self) -> CmdResult<String> {
        splitter_session::random_token().map_err(|e| CmdError::from(e.to_string()))
    }

    /// The window's job; one at a time, as before.
    fn begin_job(&self) -> CmdResult<JobGuard> {
        self.jobs
            .begin_exclusive(Owner::Ui)
            .map_err(|_| CmdError::coded(ErrorCode::SplitterBusy))
    }

    /// The window's cancel button: cancels the window's job, no other.
    fn cancel_window_jobs(&self) {
        self.jobs.cancel_owner(Owner::Ui);
    }

    /// A place (and id) for the session a job is about to make.
    fn reserve(&self) -> CmdResult<Reservation<Session>> {
        self.sessions.reserve().map_err(store_error)
    }

    fn pin(&self, id: &str, kind: PinKind) -> CmdResult<SessionPin<Session>> {
        self.sessions.pin(id, kind).map_err(store_error)
    }

    #[cfg(test)]
    fn with_session<T>(&self, id: &str, f: impl FnOnce(&Session) -> CmdResult<T>) -> CmdResult<T> {
        f(self.pin(id, PinKind::Read)?.data())
    }

    fn discard(&self, id: &str) {
        // The window's own lease would otherwise keep the session until the app ends.
        let lease = self.leases().remove(id);
        drop(lease);
        self.sessions.discard(id);
    }

    fn leases(&self) -> std::sync::MutexGuard<'_, HashMap<String, SessionPin<Session>>> {
        self.window_leases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The window names the sessions it still shows or uses: they keep (or get back) their
    /// preview lease, every other lease of the window is released (the session becomes
    /// evictable as before). Sessions that are gone are skipped.
    fn keep_window(&self, ids: &[String]) -> CmdResult<()> {
        if ids.len() > MAX_WINDOW_LEASES {
            return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
        }
        let mut leases = self.leases();
        let released: Vec<SessionPin<Session>> = {
            let gone: Vec<String> = leases
                .keys()
                .filter(|id| !ids.contains(id))
                .cloned()
                .collect();
            gone.iter().filter_map(|id| leases.remove(id)).collect()
        };
        for id in ids {
            if !leases.contains_key(id) {
                if let Ok(pin) = self.sessions.pin(id, PinKind::Preview) {
                    leases.insert(id.clone(), pin);
                }
            }
        }
        drop(leases);
        // Released outside the lease lock: a removal deletes the session's folder.
        drop(released);
        Ok(())
    }

    /// Stores a finished result of the window's job and leases it to the window in one step, so
    /// nothing can evict it before the window has seen it. A result of a job that started in an
    /// earlier catalog generation is thrown away: its model id may mean another model now.
    fn commit_for_window(
        &self,
        reservation: Reservation<Session>,
        session: Session,
    ) -> CmdResult<()> {
        if self.check_generation(session.generation).is_err() {
            let _ = std::fs::remove_dir_all(&session.dir);
            drop(reservation);
            return Err(CmdError::coded(ErrorCode::SplitterCatalogChanged));
        }
        let id = reservation.id().to_string();
        let lease = reservation.commit_pinned(session, PinKind::Preview);
        let earlier = self.leases().insert(id, lease);
        drop(earlier);
        Ok(())
    }

    /// Stores the result of an approved AI proposal under the proposal's own pin (not the
    /// window's): it stays, however many other results arrive, until the window opens it
    /// ([`Self::lease_for_window`]) and the proposal is dismissed. A result of a run that started
    /// in an earlier catalog generation is thrown away, as in [`Self::commit_for_window`].
    fn commit_for_proposal(
        &self,
        reservation: Reservation<Session>,
        session: Session,
    ) -> CmdResult<SessionPin<Session>> {
        if self.check_generation(session.generation).is_err() {
            let _ = std::fs::remove_dir_all(&session.dir);
            drop(reservation);
            return Err(CmdError::coded(ErrorCode::SplitterCatalogChanged));
        }
        Ok(reservation.commit_pinned(session, PinKind::Proposal))
    }

    /// The window takes over a result another holder kept for it (an AI proposal's result): it
    /// gets the window's preview lease, as a result of its own job does. Taken before that holder
    /// lets go, so the session is never unpinned in between.
    fn lease_for_window(&self, id: &str) -> CmdResult<()> {
        let mut leases = self.leases();
        if !leases.contains_key(id) {
            let pin = self.pin(id, PinKind::Preview)?;
            leases.insert(id.to_string(), pin);
        }
        Ok(())
    }

    /// The current catalog generation.
    fn generation(&self) -> u64 {
        self.generation.current()
    }

    /// Refuses work bound to an earlier catalog (reset, restore of a backup).
    fn check_generation(&self, generation: u64) -> CmdResult<()> {
        if generation == self.generation.current() {
            Ok(())
        } else {
            Err(CmdError::coded(ErrorCode::SplitterCatalogChanged))
        }
    }

    /// The catalog was reset or replaced: everything bound to the old one is stale. Running jobs
    /// are cancelled (their result would be refused anyway); sessions stay viewable, but saving,
    /// exporting or using them as input is refused from now on.
    pub(crate) fn catalog_changed(&self) {
        self.generation.bump();
        self.jobs.cancel_all();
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
    if is_engine_format(source) {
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

fn is_engine_format(path: &Path) -> bool {
    ["stl", "3mf", "obj"].iter().any(|e| has_extension(path, e))
}

/// The job's own copy of the model in its folder `job` (removed when the job ends): STL, OBJ and
/// 3MF are copied once as they are, every other format becomes the STL [`engine_input`] writes
/// there. Every request of the job reads this copy, so a save or replacement of the original while
/// the job runs cannot reach it, and all requests of the job see the same model. The copy costs
/// the model's size on disk once per job, for as long as the job runs; it is bounded by the
/// engine's input limit, and the job's `cancel` stops it.
pub(crate) fn job_input(source: &Path, job: &Path, cancel: &AtomicBool) -> CmdResult<PathBuf> {
    if !is_engine_format(source) {
        return engine_input(source, job);
    }
    let (_, copies) = InputSnapshot::copy_into(
        std::slice::from_ref(&source.to_path_buf()),
        job,
        &CopyLimits::for_job(cancel),
    )
    .map_err(|e| {
        log::warn!(target: "splitter", "input copy for the engine not written: {e}");
        copy_error(e)
    })?;
    copies
        .into_iter()
        .next()
        .ok_or_else(|| CmdError::coded(ErrorCode::SplitterSourceUnreadable))
}

/// A new folder for one job's input copy below `root` (removed when the job ends).
fn job_dir(root: &Path) -> CmdResult<JobDir> {
    JobDir::create(root).map_err(|e| write_failed(&e))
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
/// start the engine, cut, and check what it wrote. Only the tests cut the whole
/// model through here; the commands go through [`run_cut_figures`].
#[cfg(test)]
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
        &work_dir.with_extension("jobs"),
        work_dir,
        planes,
        cap,
        &[],
        cancel,
        progress,
    )
}

/// [`run_cut`] on the figures `object_ids` of the model only (none: the whole model). The input
/// is the job's own copy in a new folder below `jobs_root`, removed again when the cut ends.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_cut_figures(
    program: &Path,
    source: &Path,
    jobs_root: &Path,
    work_dir: &Path,
    planes: Vec<CutPlane>,
    cap: bool,
    object_ids: &[u32],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(SplitProgress),
) -> CmdResult<CutPlaneResult> {
    let out = work_dir.join("out");
    private_dir_all(&out)?;
    progress(SplitProgress {
        stage: "prepare".into(),
        done: 0,
        total: None,
    });
    let job = job_dir(jobs_root)?;
    let input = job_input(source, job.path(), cancel)?;
    let input = ops::input_for_figures(program, &input, job.path(), object_ids, cancel, progress)?;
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
    // The generation is read with the catalog entry, so the job knows which catalog `id` is from.
    let (source, generation) = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        (PathBuf::from(file.current_path()), splitter.generation())
    };
    if !source.is_file() {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [source.to_string_lossy()],
        ));
    }
    let program = engine_program(&environment)?;
    let job = splitter.begin_job()?;
    let reservation = splitter.reserve()?;
    let session_id = reservation.id().to_string();
    let root = sessions_root(&app)?;
    let dir = root.join(&session_id);
    let jobs_root = root.join("jobs");
    let cancel = job.token().flag();
    let cap = cap.unwrap_or(true);
    let work_dir = dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run_cut_figures(
            &program,
            &source,
            &jobs_root,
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
    drop(job);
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
        skipped_sections: result.skipped_sections,
    };
    splitter.commit_for_window(
        reservation,
        Session {
            dir,
            file_id: id,
            parts: result.parts,
            generation,
        },
    )?;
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
    let (source, mut args, generation) = {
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
        (
            PathBuf::from(file.current_path()),
            args,
            splitter.generation(),
        )
    };
    if !source.is_file() {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [source.to_string_lossy()],
        ));
    }
    let root = sessions_root(&app)?;
    // The earlier sessions the arguments name stay while this run reads them.
    // They must come from the same catalog as the model (not from before a reset or restore).
    let _inputs = ops::session_refs(&args)
        .iter()
        .map(|session| {
            let pin = splitter.pin(session, PinKind::Job)?;
            splitter.check_generation(pin.generation)?;
            if pin.generation != generation {
                return Err(CmdError::coded(ErrorCode::SplitterCatalogChanged));
            }
            Ok(pin)
        })
        .collect::<CmdResult<Vec<_>>>()?;
    ops::resolve_session_paths(&mut args, &root)?;
    let program = engine_program(&environment)?;
    let job = splitter.begin_job()?;
    let reservation = splitter.reserve()?;
    let session_id = reservation.id().to_string();
    let dir = root.join(&session_id);
    let out = dir.join("out");
    let jobs_root = root.join("jobs");
    let cancel = job.token().flag();
    let run_out = out.clone();
    let result = tauri::async_runtime::spawn_blocking(
        move || -> CmdResult<(serde_json::Value, Vec<String>)> {
            private_dir_all(&run_out)?;
            // The connector requests, and requests that name session files as their input, do
            // not read the model: no copy of it. Otherwise the job reads its own copy, in a folder
            // that goes away when the job ends (`_job`).
            let (_job, input) = if names_input
                || [
                    splitter_protocol::cmd::ADD_CONNECTORS,
                    splitter_protocol::cmd::PLAN_CONNECTORS,
                ]
                .contains(&command)
            {
                (None, None)
            } else {
                let job = job_dir(&jobs_root)?;
                let input = job_input(&source, job.path(), &cancel)?;
                let input = ops::input_for_figures(
                    &program,
                    &input,
                    job.path(),
                    &object_ids,
                    &cancel,
                    &mut |p| {
                        let _ = on_progress.send(p);
                    },
                )?;
                (Some(job), Some(input))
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
    drop(job);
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
    // Measured before the commit: until then the folder belongs to this job alone.
    let file_info = files.iter().map(|f| run_file_info(&dir, f)).collect();
    splitter.commit_for_window(
        reservation,
        Session {
            dir,
            file_id: id,
            parts,
            generation,
        },
    )?;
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

/// "Where to split": a read-only summary of the model `file_id` (size in world coordinates,
/// bodies, filaments, health) and, with a catalog printer, whether it fits that printer plus
/// cut planes that would split it into bed-sized parts. It writes nothing, neither takes nor
/// cancels the busy flag, and works with or without any AI feature.
///
/// UI hook: the "Split model" window can show this result before the first cut; the planes
/// are `cut_plane` input as they are.
#[tauri::command]
pub async fn splitter_describe_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    environment: State<'_, RuntimeEnvironment>,
    file_id: String,
    printer_id: Option<String>,
    margin_mm: Option<f64>,
) -> CmdResult<splitter_protocol::DescribeModelResult> {
    let id: i64 = file_id
        .parse()
        .map_err(|_| CmdError::coded(ErrorCode::InvalidCatalogId))?;
    if margin_mm.is_some_and(|m| !m.is_finite() || !(0.0..=500.0).contains(&m)) {
        return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
    }
    let (source, target) = {
        let conn = lock_db(&state)?;
        let file = db::get_file(&conn, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
        let target = printer_id
            .as_deref()
            .map(|printer| ops::target_bed(&conn, printer, margin_mm))
            .transpose()?;
        (PathBuf::from(file.current_path()), target)
    };
    if !source.is_file() {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [source.to_string_lossy()],
        ));
    }
    let program = engine_program(&environment)?;
    let root = sessions_root(&app)?;
    let work_dir = root.join(splitter.new_session_id()?);
    tauri::async_runtime::spawn_blocking(move || {
        // Formats the engine cannot read are converted into a temporary folder that goes
        // away again; the model itself is never touched.
        let result = (|| {
            let natively = ["stl", "3mf", "obj"].iter().any(|e| has_extension(&source, e));
            if !natively {
                private_dir_all(&work_dir)?;
            }
            let input = engine_input(&source, &work_dir)?;
            ops::describe_model(&program, &input, target, &AtomicBool::new(false))
        })();
        let _ = std::fs::remove_dir_all(&work_dir);
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Memory the system has free in bytes, or none where it cannot be read. The window compares it
/// with a rough need of the model before a cut.
#[tauri::command]
pub fn splitter_memory_available() -> Option<u64> {
    memory::available_bytes()
}

#[tauri::command]
pub fn splitter_cancel(splitter: State<'_, SplitterState>) {
    splitter.cancel_window_jobs();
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
    // Pinned while the file is read, so a discard or a new session cannot delete it meanwhile.
    let session = splitter.pin(&session_id, PinKind::Read)?;
    if !session.parts.iter().any(|p| p.file == file) {
        return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
    }
    let path = session.dir.join("out").join(&file);
    let budget = view_budget(budget);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let bytes = super::files::splitter_geometry_bytes_for_path(&path, budget);
        drop(session);
        bytes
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

/// The sessions the window still shows or uses (the shown result and the source of connector
/// variants; at most four). They keep their preview lease, so no newer result evicts them; the
/// window's other leases are released. An empty list releases all of them (window closed).
#[tauri::command]
pub fn splitter_keep_sessions(
    splitter: State<'_, SplitterState>,
    session_ids: Vec<String>,
) -> CmdResult<()> {
    splitter.keep_window(&session_ids)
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

/// The stem as a valid file name on every system (Windows refuses `<>:"|?*` and
/// trailing dots or spaces); `Teile` when nothing is left of it.
fn safe_stem(stem: &str) -> String {
    let stem = katalog_core::archive::safe_folder_name(stem);
    if stem.is_empty() {
        "Teile".into()
    } else {
        stem
    }
}

/// The names of series `series` (1 = the stem itself, 2 = `<stem>-2`, ...): one file is
/// `<stem>.ext`, several are `<stem>_Teil01.ext`, `<stem>_Teil02.ext`, ... With one label per
/// file (what the part is, e.g. its colour) several files are `<stem> – <label>.ext` instead.
fn series_names(
    stem: &str,
    series: usize,
    count: usize,
    extension: &str,
    labels: &[String],
) -> Vec<String> {
    let base = if series == 1 {
        stem.to_string()
    } else {
        format!("{stem}-{series}")
    };
    if count == 1 {
        return vec![format!("{base}.{extension}")];
    }
    if let Some(labels) = file_labels(labels, count) {
        return labels
            .iter()
            .map(|label| format!("{base} – {label}.{extension}"))
            .collect();
    }
    let width = count.to_string().len().max(2);
    (1..=count)
        .map(|n| format!("{base}_Teil{n:0width$}.{extension}"))
        .collect()
}

/// The labels as parts of file names: one per file, none empty, each different (a label that
/// comes twice gets its number). `None` when they cannot name the files.
fn file_labels(labels: &[String], count: usize) -> Option<Vec<String>> {
    if labels.len() != count {
        return None;
    }
    let mut out: Vec<String> = Vec::with_capacity(count);
    for label in labels {
        let short: String = label.chars().take(60).collect();
        let safe = katalog_core::archive::safe_folder_name(&short);
        if safe.is_empty() {
            return None;
        }
        let mut name = safe.clone();
        let mut n = 1;
        while out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            n += 1;
            name = format!("{safe} {n}");
        }
        out.push(name);
    }
    Some(out)
}

fn all_free(folder: &Path, names: &[String]) -> bool {
    names
        .iter()
        .all(|n| std::fs::symlink_metadata(folder.join(n)).is_err())
}

/// The names for `count` parts; when one of them is taken in `folder`, the next free
/// series (`<stem>-2...`), so parts never replace a file.
pub(crate) fn part_names(
    folder: &Path,
    stem: &str,
    count: usize,
    extension: &str,
    labels: &[String],
) -> Option<Vec<String>> {
    let stem = safe_stem(stem);
    (1..=99)
        .map(|series| series_names(&stem, series, count, extension, labels))
        .find(|names| all_free(folder, names))
}

/// What a save would write: the names for the stem as typed, the ones of them that
/// already exist, and a free stem to suggest instead (`None` while the names are free).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaveNamesDto {
    pub file_names: Vec<String>,
    pub taken: Vec<String>,
    pub suggestion: Option<String>,
}

pub(crate) fn save_names(
    folder: &Path,
    stem: &str,
    count: usize,
    extension: &str,
    labels: &[String],
) -> SaveNamesDto {
    let stem = safe_stem(stem);
    let file_names = series_names(&stem, 1, count, extension, labels);
    let taken: Vec<String> = file_names
        .iter()
        .filter(|n| std::fs::symlink_metadata(folder.join(n)).is_ok())
        .cloned()
        .collect();
    let suggestion = if taken.is_empty() {
        None
    } else {
        (2..=99)
            .find(|&series| {
                all_free(
                    folder,
                    &series_names(&stem, series, count, extension, labels),
                )
            })
            .map(|series| format!("{stem}-{series}"))
    };
    SaveNamesDto {
        file_names,
        taken,
        suggestion,
    }
}

/// The path as the file system resolves it (links followed); for a file that does not
/// exist yet, its resolved folder plus its name.
fn resolved(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok().or_else(|| {
        let parent = path.parent()?.canonicalize().ok()?;
        Some(parent.join(path.file_name()?))
    })
}

/// Whether `target` is the file `source` (directly, through a symbolic link or a
/// differently written path). On systems whose file names ignore case, case is ignored.
pub(crate) fn is_same_file(target: &Path, source: &Path) -> bool {
    let (Some(a), Some(b)) = (resolved(target), resolved(source)) else {
        return target == source;
    };
    if cfg!(any(windows, target_os = "macos")) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// How `write_parts` names the files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Naming {
    /// Exactly the names of the typed stem; a taken name is an error (the save dialog
    /// checked them and the user confirmed these names).
    Exact,
    /// The next free series when a name is taken.
    NextFree,
}

/// One label per written file from one label per chosen part (the first part of a file names
/// it); empty when the labels do not match the parts.
pub(crate) fn labels_per_file<P: std::borrow::Borrow<CutPartInfo>>(
    parts: &[P],
    labels: &[String],
) -> Vec<String> {
    if labels.len() != parts.len() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    parts
        .iter()
        .zip(labels)
        .filter(|(p, _)| seen.insert(p.borrow().file.clone()))
        .map(|(_, label)| label.clone())
        .collect()
}

/// Writes the chosen parts of a session into `folder` as new files. Several parts
/// of a multi-object project can live in one engine file; each file is written once.
/// Nothing is ever written onto `source`, the model that was split, nor onto any other file.
///
/// `session_parts`: every part of the session. One of them that shares its file with a chosen
/// part, but is not chosen itself, is left out of the written file.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_parts(
    session_dir: &Path,
    session_parts: &[CutPartInfo],
    parts: &[&CutPartInfo],
    folder: &Path,
    stem: &str,
    format: PartFormat,
    source: &Path,
    naming: Naming,
    labels: &[String],
) -> CmdResult<Vec<PathBuf>> {
    let mut seen = std::collections::HashSet::new();
    let files: Vec<&str> = parts
        .iter()
        .map(|p| p.file.as_str())
        .filter(|f| seen.insert(*f))
        .collect();
    let labels = labels_per_file(parts, labels);
    let names = match naming {
        Naming::NextFree => part_names(folder, stem, files.len(), format.extension(), &labels)
            .ok_or_else(|| CmdError::coded(ErrorCode::SplitterTargetTaken))?,
        Naming::Exact => {
            let plan = save_names(folder, stem, files.len(), format.extension(), &labels);
            if let Some(name) = plan.taken.first() {
                if is_same_file(&folder.join(name), source) {
                    return Err(CmdError::coded(ErrorCode::SplitterTargetIsSource));
                }
                return Err(CmdError::coded_with(
                    ErrorCode::SplitterTargetExists,
                    [name.clone()],
                ));
            }
            plan.file_names
        }
    };
    if names
        .iter()
        .any(|name| is_same_file(&folder.join(name), source))
    {
        return Err(CmdError::coded(ErrorCode::SplitterTargetIsSource));
    }
    let mut written = Vec::with_capacity(files.len());
    let fail = |written: &[PathBuf], e: std::io::Error| {
        // Leave nothing half done behind in the user's folder.
        for path in written {
            let _ = std::fs::remove_file(path);
        }
        write_failed(&e)
    };
    for (file, name) in files.into_iter().zip(names) {
        let source = session_dir.join("out").join(file);
        let target = folder.join(name);
        let engine_is_3mf = has_extension(&source, "3mf");
        let in_file: Vec<_> = parts.iter().filter(|p| p.file == file).collect();
        // Parts the engine put into this file that the user did not choose.
        let unticked: std::collections::BTreeSet<u32> = session_parts
            .iter()
            .filter(|p| p.file == file)
            .filter_map(|p| p.object_id)
            .filter(|id| !in_file.iter().any(|p| p.object_id == Some(*id)))
            .collect();
        let result = match (format, engine_is_3mf) {
            // The engine's 3MF gets the part name as object name, so the parts differ in the slicer.
            (PartFormat::ThreeMf, true) => {
                // Parts the engine gave no object id (fit to printer, colour split, ...): all objects.
                let ids: Vec<u32> = if in_file.iter().any(|p| p.object_id.is_none()) {
                    Vec::new()
                } else {
                    in_file.iter().filter_map(|p| p.object_id).collect()
                };
                let stem = target.file_stem().map(|s| s.to_string_lossy().into_owned());
                threemf_out::copy_3mf_named(
                    &source,
                    &target,
                    &ids,
                    &unticked,
                    stem.as_deref().unwrap_or_default(),
                )
            }
            // The engine's file already has the wanted format: copy it as it is.
            (PartFormat::Stl, false) => threemf_out::copy_new(&source, &target),
            (PartFormat::ThreeMf, false) => threemf_out::write_part_3mf(&source, &target, stem),
            (PartFormat::Stl, true) => katalog_core::read::load_render_meshes(&source)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.message))
                .and_then(|meshes| {
                    let refs: Vec<&RenderMesh> = meshes
                        .iter()
                        .filter(|m| !m.indices.is_empty())
                        .filter(|m| !m.build_object.is_some_and(|id| unticked.contains(&id)))
                        .collect();
                    stl::write_stl_file_new_as(&target, Some(&source), &refs, StlFormat::Binary)
                        .map(|_| ())
                        .map_err(|e| match e {
                            stl::StlWriteError::Io(e) => e,
                            stl::StlWriteError::TargetExists => {
                                std::io::ErrorKind::AlreadyExists.into()
                            }
                            other => std::io::Error::other(other),
                        })
                }),
        };
        // Each writer removes its own incomplete file; anything else at `target` is not ours.
        if let Err(e) = result {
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

/// The session (pinned for the save or export), the model id, the chosen parts, the model's path
/// and its catalog name.
type SaveSource = (SessionPin<Session>, i64, Vec<CutPartInfo>, PathBuf, String);

/// Refused when the session is from an earlier catalog: its model id may name another model now.
fn save_source(
    state: &State<'_, AppState>,
    splitter: &SplitterState,
    session_id: &str,
    indices: &[usize],
) -> CmdResult<SaveSource> {
    let session = splitter.pin(session_id, PinKind::Save)?;
    splitter.check_generation(session.generation)?;
    let file_id = session.file_id;
    let parts = selected_parts(&session, indices)?
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    let conn = lock_db(state)?;
    let file = db::get_file(&conn, file_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| CmdError::coded(ErrorCode::ModelNotFoundOrTrashed))?;
    Ok((
        session,
        file_id,
        parts,
        PathBuf::from(file.current_path()),
        file.name.clone(),
    ))
}

/// A share of the catalog for a save or export: while it is held, no reset or restore can replace
/// the catalog (they wait for it, or report `importActive`), and it waits for one that is running.
/// So a save that started in one catalog never imports into or links with another one.
async fn catalog_share(
    state: &State<'_, AppState>,
) -> CmdResult<katalog_core::import::CatalogShare> {
    let gate = state.import_jobs.gate.clone();
    tauri::async_runtime::spawn_blocking(move || gate.import())
        .await
        .map_err(|e| CmdError::from(e.to_string()))
}

/// The folder a save writes into: the original's folder when none is given, otherwise a
/// folder the user picked in the app's folder dialog, a catalog folder or the original's
/// folder. Anything else the interface sends is refused.
pub(crate) fn save_folder(
    conn: &Connection,
    approved: &super::archives::ApprovedTargets,
    source: &Path,
    folder: Option<&str>,
) -> CmdResult<PathBuf> {
    let home = source.parent().map(Path::to_path_buf);
    let folder = match folder.filter(|f| !f.trim().is_empty()) {
        None => home.clone().ok_or_else(|| {
            CmdError::coded_with(ErrorCode::FileMissingOnDisk, [source.to_string_lossy()])
        })?,
        Some(f) => {
            let path = PathBuf::from(f);
            let at_home = home.as_deref().is_some_and(|h| is_same_file(&path, h));
            if !at_home && !super::archives::target_is_approved(conn, approved, &path) {
                return Err(CmdError::coded(ErrorCode::ArchiveTargetNotApproved));
            }
            path
        }
    };
    let is_dir = std::fs::metadata(&folder)
        .map(|meta| meta.is_dir())
        .or_else(
            |e| match katalog_core::file_error::FileError::classify(&e).code() {
                Some(code) => Err(CmdError::coded(code)),
                None => Ok(false),
            },
        )?;
    if !is_dir {
        return Err(CmdError::coded_with(
            ErrorCode::FileMissingOnDisk,
            [folder.to_string_lossy()],
        ));
    }
    check_catalog_root(conn, &folder)?;
    Ok(folder)
}

// Folder probes can block just like writes. Use a separate read connection
// so a disconnected share cannot hold the application's database mutex.
async fn checked_save_folder(
    app: &tauri::AppHandle,
    source: &Path,
    folder: Option<String>,
) -> CmdResult<PathBuf> {
    let app = app.clone();
    let source = source.to_owned();
    let intended = folder.clone().unwrap_or_else(|| {
        source
            .parent()
            .unwrap_or(Path::new(""))
            .to_string_lossy()
            .into_owned()
    });
    storage_task(move || -> CmdResult<_> {
        let state = app.state::<AppState>();
        let approved = app.state::<super::archives::ApprovedTargets>();
        let conn = db::open_read_only(&state.db_path)?;
        let folder = save_folder(&conn, &approved, &source, folder.as_deref())?;
        reject_if_sensitive_path(&folder, &state.sensitive_dirs)?;
        Ok(folder)
    })
    .await
    .map_err(|mut error| {
        if error.params.last() != Some(&intended) {
            error.params.push(intended);
        }
        error
    })
}

/// How many files the chosen parts become (several parts can share one engine file).
fn file_count(parts: &[CutPartInfo]) -> usize {
    parts
        .iter()
        .map(|p| p.file.as_str())
        .collect::<std::collections::HashSet<_>>()
        .len()
}

/// The name of the bundle the original already belongs to, if any.
pub(crate) fn original_bundle(conn: &Connection, original: i64) -> Option<String> {
    conn.query_row(
        "SELECT b.name FROM bundles b JOIN bundle_members m ON m.bundle_id = b.id WHERE m.file_id = ?1",
        [original],
        |r| r.get(0),
    )
    .ok()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePlanDto {
    /// The folder the files would go to.
    pub folder: String,
    /// The original's folder (the default).
    pub default_folder: String,
    /// File name of the original, so the dialog can say it stays as it is.
    pub original_file: String,
    #[serde(flatten)]
    pub names: SaveNamesDto,
    /// One of the taken names is the original model itself.
    pub hits_original: bool,
    /// The bundle the original already belongs to; the parts would join it.
    pub existing_bundle: Option<String>,
}

/// What a save with this name, format and folder would write, without writing anything:
/// the save dialog shows the names, and a name that is taken before the user confirms.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn splitter_plan_save(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    session_id: String,
    indices: Vec<usize>,
    format: PartFormat,
    name: Option<String>,
    folder: Option<String>,
    labels: Option<Vec<String>>,
) -> CmdResult<SavePlanDto> {
    let (_, file_id, parts, source, _) = save_source(&state, &splitter, &session_id, &indices)?;
    let existing_bundle = original_bundle(&*lock_db(&state)?, file_id);
    let folder = checked_save_folder(&app, &source, folder).await?;
    let intended = folder.to_string_lossy().into_owned();
    storage_task(move || -> CmdResult<_> {
        let stem = base_name(name.as_deref(), &source);
        let names = save_names(
            &folder,
            &stem,
            file_count(&parts),
            format.extension(),
            &labels_per_file(&parts, &labels.unwrap_or_default()),
        );
        // The original itself is never a target; the dialog says so instead of "file exists".
        let hits_original = names
            .taken
            .iter()
            .any(|n| is_same_file(&folder.join(n), &source));
        Ok(SavePlanDto {
            folder: folder.to_string_lossy().into_owned(),
            default_folder: source
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            original_file: source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            names,
            hits_original,
            existing_bundle,
        })
    })
    .await
    .map_err(|mut error| {
        error.params.push(intended);
        error
    })
}

/// Saving and exporting parts share it: a slow run must not be repeated beside itself.
static SAVING_PARTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Saves parts of a session as new catalog models (by default next to the original), and
/// groups the original with them as a "parts" bundle (or adds them to the bundle the
/// original already belongs to). The original file is never written: the parts get new
/// names, a taken name or the original's own path is refused.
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
    folder: Option<String>,
    bundle_name: Option<String>,
    labels: Option<Vec<String>>,
) -> CmdResult<SavedPartsDto> {
    let _saving = RunGuard::start(&SAVING_PARTS)?;
    // Held until the parts are imported and linked: the catalog cannot be replaced meanwhile.
    let _catalog = catalog_share(&state).await?;
    // The pin keeps the session's files until they are written, even if the window discards it.
    let (session, file_id, parts, source, display) =
        save_source(&state, &splitter, &session_id, &indices)?;
    // With a folder the save dialog confirmed exactly these names.
    let naming = if folder.is_some() {
        Naming::Exact
    } else {
        Naming::NextFree
    };
    let folder = checked_save_folder(&app, &source, folder).await?;
    let stem = base_name(name.as_deref(), &source);
    if link_original.unwrap_or(true) {
        let conn = lock_db(&state)?;
        check_bundle_capacity(&conn, file_id, file_count(&parts))?;
    }
    let written = storage_job(&app, {
        let (folder, stem, source) = (folder.clone(), stem.clone(), source.clone());
        let labels = labels.unwrap_or_default();
        move || {
            write_parts(
                &session.dir,
                &session.parts,
                &parts.iter().collect::<Vec<_>>(),
                &folder,
                &stem,
                format,
                &source,
                naming,
                &labels,
            )
        }
    })
    .await?;
    // A drop without target folder catalogues the files where they are.
    // The app wrote these files itself: register them like a drop so the import accepts them.
    state.import_jobs.observe_drop(&written);
    // (the job is labelled `Splitter`, not "Ablegen": nothing was dropped by the user)
    let imported = super::legacy_models(
        app.clone(),
        SAVED_PARTS_SOURCE,
        Some(written.clone()),
        None,
    )
    .await?;
    let file_ids: Vec<String> = imported.imported.iter().map(|m| m.id.clone()).collect();
    // A drop without target folder leaves the files without a folder row: file them into the
    // catalog folder of the save target, like the disk scan does.
    let mut imported = imported;
    if !file_ids.is_empty() {
        let conn = lock_db(&state)?;
        if let Err(e) = place_in_catalog_folder(&conn, &folder, &file_ids) {
            log::warn!(target: "splitter", "Teile ohne Katalogordner geblieben: {e}");
        }
        // The window merges these models into its list as they are.
        if let Err(e) = sync_imported_folders(&conn, &mut imported.imported) {
            log::warn!(target: "splitter", "Ordner der Teile nicht aktualisiert: {e}");
        }
    }
    let (bundle_id, bundle_error) = if link_original.unwrap_or(true) && !file_ids.is_empty() {
        let conn = lock_db(&state)?;
        let bundle = bundle_name_for(bundle_name.as_deref(), &display);
        match link_parts(&conn, file_id, &bundle, &file_ids) {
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

/// The import answered before the parts got their folder, so its models still say "no folder".
/// The window puts them into its list unchanged (and keeps them there until a restart): read
/// the folder the database now has back into them.
pub(crate) fn sync_imported_folders(
    conn: &Connection,
    models: &mut [katalog_core::read::ModelFileDto],
) -> Result<(), String> {
    let ids = models.iter().map(|m| m.id.clone()).collect();
    let current = katalog_core::read::list_files_by_ids(conn, ids).map_err(|e| e.to_string())?;
    for model in models {
        if let Some(now) = current.iter().find(|c| c.id == model.id) {
            model.folder_id.clone_from(&now.folder_id);
        }
    }
    Ok(())
}

/// Gives freshly imported parts the catalog folder of `folder` (the save target): the nearest
/// cataloged folder at or above it, with the missing levels below created like the disk scan
/// does (`ensure_folder_chain`). A target outside every catalog folder leaves the parts as
/// they are. Returns the folder id used.
pub(crate) fn place_in_catalog_folder(
    conn: &Connection,
    folder: &Path,
    file_ids: &[String],
) -> Result<Option<i64>, String> {
    let canonical = folder.canonicalize().ok();
    let known = db::list_folders(conn).map_err(|e| e.to_string())?;
    let nearest = |dir: &Path| {
        known
            .iter()
            .filter(|f| dir.starts_with(Path::new(&f.path)))
            .max_by_key(|f| f.path.len())
    };
    let Some((root, dir)) = [Some(folder), canonical.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|d| nearest(d).map(|f| (PathBuf::from(&f.path), d)))
    else {
        return Ok(None);
    };
    // The same rows the import writes; `disk_apply` is Linux-only, the db calls are not.
    let root_is_new = !db::folder_path_exists(conn, &root).map_err(|e| e.to_string())?;
    let id = db::ensure_folder_path(conn, &root, dir).map_err(|e| e.to_string())?;
    if root_is_new {
        db::attach_folder_to_parent_by_path(conn, &root).map_err(|e| e.to_string())?;
    }
    for file in file_ids {
        conn.execute(
            "UPDATE files SET folder_id = ?1 WHERE id = ?2 AND folder_id IS NULL",
            rusqlite::params![id, file],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(Some(id))
}

/// Name of a new parts bundle: the one the user typed (at most 120 characters, as the
/// catalog allows), otherwise the original's file name without extension.
pub(crate) fn bundle_name_for(typed: Option<&str>, original: &str) -> String {
    let typed: String = typed
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let typed = typed.trim();
    if !typed.is_empty() {
        return typed.to_string();
    }
    Path::new(original)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Teile".into())
}

/// Puts the new parts into the original's bundle, or makes a new "parts" bundle
/// of the original and its parts named `name`. A failure (bundle full, ...) only costs the link.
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
            katalog_core::write::create_bundle_with(
                conn,
                name.to_string(),
                "parts".into(),
                members,
                None,
                None,
            )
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

/// Exports parts of a session into a folder; nothing is added to the catalog. Without a
/// folder the folder dialog asks for one. The original file is never written.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn splitter_export_parts(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    session_id: String,
    indices: Vec<usize>,
    format: PartFormat,
    name: Option<String>,
    folder: Option<String>,
    labels: Option<Vec<String>>,
) -> CmdResult<Option<SavedPartsDto>> {
    let _catalog = catalog_share(&state).await?;
    let (session, _, parts, source, _) = save_source(&state, &splitter, &session_id, &indices)?;
    let (folder, naming) = if folder.is_some() {
        (
            checked_save_folder(&app, &source, folder).await?,
            Naming::Exact,
        )
    } else {
        let start = source.parent().map(Path::to_path_buf);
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
        let app = app.clone();
        let folder = storage_task(move || -> CmdResult<_> {
            let state = app.state::<AppState>();
            let conn = db::open_read_only(&state.db_path)?;
            check_catalog_root(&conn, &folder)?;
            reject_if_sensitive_path(&folder, &state.sensitive_dirs)?;
            Ok(folder)
        })
        .await?;
        (folder, Naming::NextFree)
    };
    let _saving = RunGuard::start(&SAVING_PARTS)?;
    let stem = base_name(name.as_deref(), &source);
    let written = storage_job(&app, {
        let folder = folder.clone();
        let labels = labels.unwrap_or_default();
        move || {
            write_parts(
                &session.dir,
                &session.parts,
                &parts.iter().collect::<Vec<_>>(),
                &folder,
                &stem,
                format,
                &source,
                naming,
                &labels,
            )
        }
    })
    .await?;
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
