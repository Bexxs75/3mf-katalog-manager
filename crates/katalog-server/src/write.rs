//! Explicit write allowlist, bounded admission, and transport-neutral core dispatch.
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use katalog_core::error_code::{ErrorCode, LEGACY_CODES};
use katalog_core::write::{web, CodedKind, Connection, WriteError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use tokio::sync::Semaphore;
pub const FILE_OPS_COMMANDS: &[&str] = &[
    "rename_file",
    "move_files_to_folder",
    "delete_files",
    "restore_file",
    "delete_file_permanently",
    "empty_trash_start",
    "empty_trash_block",
    "create_folder",
    "rename_folder",
    "move_folder",
    "remove_folder_from_catalog",
    "trash_folder_start",
    "trash_folder_block",
    "remove_companion",
    "restore_companion",
    "disk_sync_preview",
    "disk_sync_apply_start",
    "disk_sync_apply_block",
    "preview_date_rename",
    "apply_date_rename",
];
pub const WRITE_COMMANDS: &[&str] = &[
    "add_source_folder",
    "remove_source_folder",
    "reject_source_files",
    "reset_rejected_source_files",
    "set_source_check_on_start",
    "set_printer_link_enabled",
    "test_printer_connection",
    "clear_printer_api_key",
    "remove_printer_connection",
    "include_older_printer_history",
    "sync_printers_now",
    "ignore_printer_job",
    "set_printer_job_failure",
    "confirm_printer_jobs",
    "rename_file",
    "move_files_to_folder",
    "delete_files",
    "restore_file",
    "delete_file_permanently",
    "empty_trash_start",
    "empty_trash_block",
    "create_folder",
    "rename_folder",
    "move_folder",
    "remove_folder_from_catalog",
    "trash_folder_start",
    "trash_folder_block",
    "remove_companion",
    "restore_companion",
    "disk_sync_preview",
    "disk_sync_apply_start",
    "disk_sync_apply_block",
    "preview_date_rename",
    "apply_date_rename",
    "set_sync_on_start",
    "set_sync_auto_add",
    "remove_files_from_catalog",
    "start_source_import",
    "start_upload_import",
    "discard_upload",
    "cancel_import",
    "set_favorite",
    "set_print_status",
    "add_tag",
    "remove_tag",
    "rename_tag",
    "merge_tags",
    "set_license",
    "set_creator",
    "set_source_url",
    "add_print_log_entry",
    "delete_print_log_entry",
    "mark_file_viewed",
    "add_to_queue",
    "remove_from_queue",
    "reorder_queue",
    "create_collection",
    "rename_collection",
    "delete_collection",
    "add_files_to_collection",
    "remove_file_from_collection",
    "reorder_collection",
    "create_bundle",
    "update_bundle",
    "add_files_to_bundle",
    "remove_files_from_bundle",
    "dissolve_bundle",
    "update_bundle_member",
    "add_filament_spool",
    "update_filament_spool",
    "set_spool_print_temperatures",
    "delete_filament_spool",
    "add_printer",
    "rename_printer",
    "update_printer_details",
    "set_printer_image",
    "reorder_printers",
    "delete_printer",
    "add_unit",
    "update_unit",
    "delete_unit",
    "reorder_units",
    "load_spool",
    "unload_spool",
    "restock_filament_spool",
    "consume_resin",
    "set_render_snapshot",
    "set_custom_image",
    "rescan_file_metadata",
    "set_auto_tagging",
    "block_auto_tag",
    "unblock_auto_tag",
];
/// Writes that have their own route instead of an invoke command (a streamed body); they
/// are audited and replay-protected like a command but never reach `/api/invoke/`.
pub const ROUTE_WRITES: &[&str] = &[
    "add_companion",
    "backup_upload",
    "backup_discard",
    "backup_restore",
];
/// File operations that act on one companion file and are safe to repeat: the second
/// request of the same id gets the stored answer instead of "already in the trash".
pub(crate) fn companion_edit_command(command: &str) -> bool {
    matches!(command, "remove_companion" | "restore_companion")
}
pub(crate) fn image_command(command: &str) -> bool {
    matches!(
        command,
        "add_print_log_entry"
            | "add_filament_spool"
            | "update_filament_spool"
            | "set_render_snapshot"
            | "set_custom_image"
            | "set_printer_image"
    )
}
pub(crate) fn body_limit(command: &str) -> usize {
    if image_command(command) {
        katalog_core::write::MAX_CUSTOM_IMAGE_BYTES * 4 / 3 + 16 * 1024
    } else if matches!(command, "preview_printer_job" | "confirm_printer_jobs") {
        // The dialog combines all printers. Allow 16 quoted i64 spool IDs,
        // two more IDs and the JSON keys/separators per decision.
        32 + web::MAX_PRINTERS as usize * katalog_core::db::printer_link::MAX_OPEN_JOBS * 464
    } else if command == "disk_sync_preview" {
        256 * 1024
    } else if command == "apply_date_rename" {
        384 * 1024
    } else if WRITE_COMMANDS.contains(&command) {
        16 * 1024
    } else {
        64 * 1024
    }
}
pub(crate) struct WriteGate {
    pub conn: Arc<Mutex<Connection>>,
    pub admission: Arc<Semaphore>,
    pub worker: Arc<Semaphore>,
    /// Lives with the gate because only write commands are replay-protected.
    pub idem: Arc<crate::idempotency::Store>,
    /// One file scan at a time: parsing is the only write-side work that needs real memory and CPU.
    pub rescan: Arc<Semaphore>,
}
impl WriteGate {
    pub fn new(conn: Connection) -> Self {
        Self {
            conn: Arc::new(Mutex::new(conn)),
            admission: Arc::new(Semaphore::new(33)),
            worker: Arc::new(Semaphore::new(1)),
            idem: Arc::default(),
            rescan: Arc::new(Semaphore::new(1)),
        }
    }
}
/// Requests a session may send in one burst.
pub(crate) const BUCKET_BURST: u64 = 120;
/// Sustained requests per second and session. The web surface sends bulk metadata actions
/// (tag, favourite, status, queue, collection for a whole selection) as one request per model, four
/// at a time, and the client waits out a 429 and retries; this rate keeps a selection of a
/// few thousand models to well under a minute while capping a runaway client far below what
/// the single write connection could take.
pub(crate) const BUCKET_REFILL_PER_SECOND: u64 = 30;
#[derive(Clone)]
pub(crate) struct Bucket {
    tokens: u64,
    updated: u64,
}
impl Bucket {
    pub fn new(now: u64) -> Self {
        Self {
            tokens: BUCKET_BURST,
            updated: now,
        }
    }
    pub fn take(&mut self, now: u64) -> bool {
        self.tokens = self
            .tokens
            .saturating_add(now.saturating_sub(self.updated).saturating_mul(BUCKET_REFILL_PER_SECOND))
            .min(BUCKET_BURST);
        self.updated = now;
        if self.tokens == 0 {
            false
        } else {
            self.tokens -= 1;
            true
        }
    }
}
pub(crate) struct WriteAudit {
    now: u64,
    session: u64,
    command: &'static str,
    pub status: u16,
}
#[derive(Default)]
pub(crate) struct WriteProgress {
    pub changes: AtomicU64,
    pub completed_items: AtomicU64,
    /// Set when the answer came from the request-id store instead of a new execution.
    pub replay: std::sync::atomic::AtomicBool,
    pub file_ids: Mutex<Vec<i64>>,
    /// Row ids of companion files an operation touched; never names or paths.
    pub companion_ids: Mutex<Vec<i64>>,
    pub audit: std::sync::OnceLock<WriteAudit>,
}
/// Finalizes only once access checks have returned or the request was cancelled.
/// Progress can outlive the HTTP future while blocking database work finishes.
pub(crate) struct AuditCompletion {
    command: String,
    headers: HeaderMap,
    cookie_name: &'static str,
    now: u64,
    pub status: u16,
    pub progress: Arc<WriteProgress>,
}
impl AuditCompletion {
    pub fn new(command: &str, headers: &HeaderMap, cookie_name: &'static str, now: u64) -> Self {
        Self {
            command: command.into(),
            headers: headers.clone(),
            cookie_name,
            now,
            // Log-only convention: the caller cancelled, so no HTTP response exists.
            status: 499,
            progress: Arc::new(WriteProgress::default()),
        }
    }
}
impl Drop for AuditCompletion {
    fn drop(&mut self) {
        let mut record = WriteAudit::new(&self.command, &self.headers, self.cookie_name, self.now);
        record.status = self.status;
        let _ = self.progress.audit.set(record);
    }
}
impl WriteAudit {
    pub fn new(command: &str, headers: &HeaderMap, cookie_name: &str, now: u64) -> Self {
        let token = headers
            .get("cookie")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| {
                s.split(';')
                    .filter_map(|c| c.trim().split_once('='))
                    .find(|(name, _)| *name == cookie_name)
            })
            .map(|(_, v)| v)
            .unwrap_or("");
        Self {
            now,
            session: session_fingerprint(token),
            command: WRITE_COMMANDS
                .iter()
                .chain(ROUTE_WRITES)
                .copied()
                .find(|c| *c == command)
                .expect("allowlisted audit"),
            status: 500,
        }
    }
}
pub(crate) fn session_fingerprint(token: &str) -> u64 {
    use std::hash::BuildHasher;
    static HASH: std::sync::LazyLock<std::collections::hash_map::RandomState> =
        std::sync::LazyLock::new(std::collections::hash_map::RandomState::new);
    HASH.hash_one(token) & 0xffff_ffff
}
impl WriteProgress {
    pub fn set_file_ids(&self, ids: &[i64]) {
        *self.file_ids.lock().unwrap() = ids.to_vec();
    }
    pub fn set_companion_ids(&self, ids: &[i64]) {
        *self.companion_ids.lock().unwrap() = ids.to_vec();
    }
    fn line(&self, audit: &WriteAudit) -> String {
        let metric = if FILE_OPS_COMMANDS.contains(&audit.command)
            || ROUTE_WRITES.contains(&audit.command)
        {
            // Completed logical items include successful no-ops, not changed rows.
            format!(
                "completed_items={}",
                self.completed_items.load(Ordering::Relaxed)
            )
        } else {
            format!("changes={}", self.changes.load(Ordering::Relaxed))
        };
        let ids = self.file_ids.lock().unwrap();
        let detail =
            if audit.command == "empty_trash_start" || audit.command == "trash_folder_start" {
                format!("count={} ids={:?}", ids.len(), &ids[..ids.len().min(10)])
            } else {
                format!("ids={:?}", *ids)
            };
        let companions = self.companion_ids.lock().unwrap();
        let detail = if companions.is_empty() {
            detail
        } else {
            format!(
                "{detail} companions={:?}",
                &companions[..companions.len().min(10)]
            )
        };
        let replay = if self.replay.load(Ordering::Relaxed) {
            " replay=1"
        } else {
            ""
        };
        format!(
            "write time={} session={:08x} command={} status={} {} {}{}",
            audit.now, audit.session, audit.command, audit.status, metric, detail, replay
        )
    }
}
impl Drop for WriteProgress {
    fn drop(&mut self) {
        if let Some(audit) = self.audit.get() {
            eprintln!("{}", self.line(audit));
        }
    }
}
#[cfg(test)]
mod fileops_audit_tests {
    use super::*;
    #[test]
    fn single_record_correlates_fingerprint_ids_and_completed_items_without_contents() {
        let mut headers = HeaderMap::new();
        headers.insert("cookie", "katalog_session=secret-session".parse().unwrap());
        headers.insert("x-name", "private-model.3mf".parse().unwrap());
        let file = WriteAudit::new("rename_file", &headers, "katalog_session", 100);
        let metadata = WriteAudit::new("set_favorite", &headers, "katalog_session", 100);
        assert_eq!(file.session, metadata.session);
        assert_eq!(file.session, session_fingerprint("secret-session"));
        let progress = WriteProgress::default();
        progress.set_file_ids(&[12, 34]);
        progress.completed_items.store(2, Ordering::Relaxed);
        let line = progress.line(&file);
        assert!(line.contains("ids=[12, 34]"));
        assert!(line.contains("completed_items=2"));
        assert!(!line.contains("changes="));
        assert!(!line.contains("secret-session"));
        assert!(!line.contains("private-model"));
    }
    #[test]
    fn companion_edits_are_audited_as_file_operations_by_model_id_without_names() {
        let mut headers = HeaderMap::new();
        headers.insert("cookie", "katalog_session=secret-session".parse().unwrap());
        for command in ["remove_companion", "restore_companion"] {
            assert!(
                FILE_OPS_COMMANDS.contains(&command)
                    && WRITE_COMMANDS.contains(&command)
                    && companion_edit_command(command)
            );
            let audit = WriteAudit::new(command, &headers, "katalog_session", 100);
            let progress = WriteProgress::default();
            progress.set_file_ids(&[7]);
            progress.completed_items.store(1, Ordering::Relaxed);
            let line = progress.line(&audit);
            assert!(
                line.contains(&format!("command={command}"))
                    && line.contains("completed_items=1")
                    && line.contains("ids=[7]"),
                "{line}"
            );
            assert!(
                !line.contains("changes=")
                    && !line.contains("pic.png")
                    && !line.contains("secret-session")
            );
        }
        assert!(!companion_edit_command("delete_files"));
    }
    #[test]
    fn a_companion_upload_is_audited_by_model_and_row_id_without_the_file_name() {
        let mut headers = HeaderMap::new();
        headers.insert("cookie", "katalog_session=secret-session".parse().unwrap());
        headers.insert("x-upload-name", "private-plan.pdf".parse().unwrap());
        assert!(
            ROUTE_WRITES.contains(&"add_companion") && !WRITE_COMMANDS.contains(&"add_companion")
        );
        let audit = WriteAudit::new("add_companion", &headers, "katalog_session", 100);
        let progress = WriteProgress::default();
        progress.set_file_ids(&[7]);
        progress.set_companion_ids(&[31]);
        progress.completed_items.store(1, Ordering::Relaxed);
        let line = progress.line(&audit);
        assert!(
            line.contains("command=add_companion")
                && line.contains("completed_items=1")
                && line.contains("ids=[7]")
                && line.contains("companions=[31]"),
            "{line}"
        );
        assert!(
            !line.contains("private-plan")
                && !line.contains("secret-session")
                && !line.contains("changes=")
        );
    }
    #[test]
    fn companion_row_ids_are_logged_apart_from_model_ids() {
        let audit = WriteAudit {
            now: 1,
            session: 2,
            command: "empty_trash_block",
            status: 200,
        };
        let progress = WriteProgress::default();
        progress.set_file_ids(&[4]);
        assert!(!progress.line(&audit).contains("companions"));
        progress.set_companion_ids(&[9, 11]);
        let line = progress.line(&audit);
        assert!(
            line.contains("ids=[4]") && line.contains("companions=[9, 11]"),
            "{line}"
        );
    }
    #[test]
    fn replayed_answer_is_marked_in_the_audit_line() {
        let audit = WriteAudit {
            now: 1,
            session: 2,
            command: "create_collection",
            status: 200,
        };
        let progress = WriteProgress::default();
        assert!(!progress.line(&audit).contains("replay"));
        progress.replay.store(true, Ordering::Relaxed);
        assert!(progress.line(&audit).ends_with(" replay=1"));
    }
    #[test]
    fn empty_trash_start_logs_count_and_only_first_ten_ids() {
        let start = WriteAudit {
            now: 1,
            session: 2,
            command: "empty_trash_start",
            status: 200,
        };
        let progress = WriteProgress::default();
        progress.set_file_ids(&(1..=500).collect::<Vec<i64>>());
        let line = progress.line(&start);
        assert!(line.contains("count=500"));
        assert!(line.contains("ids=[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]"));
        assert!(!line.contains("11,"));
    }
}
pub(crate) fn retry(status: u16) -> Response {
    let mut r = super::web::error_coded(status, ErrorCode::WebWriteBusy, &[]);
    r.headers_mut().insert("retry-after", "1".parse().unwrap());
    r
}
/// An uncoded rejection of the core. Only the codes that predate the registry (the
/// image upload ones the web client keys on) pass through; any other text is logged
/// and answered with a generic code, so no German sentence reaches the client.
fn legacy_or_refusal(status: u16, message: &str) -> Response {
    if LEGACY_CODES.contains(&message) {
        return (
            StatusCode::from_u16(status).unwrap(),
            Json(serde_json::json!({"message": message, "expected": true})),
        )
            .into_response();
    }
    eprintln!("write rejection without a code");
    super::web::error_coded(
        status,
        if status == 404 {
            ErrorCode::WebNotFound
        } else {
            ErrorCode::ReqInvalidArguments
        },
        &[],
    )
}
fn map_error(e: WriteError) -> Box<Response> {
    Box::new(match e {
        WriteError::Invalid { message } => legacy_or_refusal(422, &message),
        WriteError::NotFound { message } => legacy_or_refusal(404, &message),
        WriteError::Coded { kind, code, params } => super::web::error_coded(
            match kind {
                CodedKind::Invalid => 422,
                CodedKind::NotFound => 404,
            },
            code,
            &params,
        ),
        WriteError::Busy { .. } => retry(503),
        WriteError::Other { kind, .. } => {
            eprintln!("write error_kind={kind}");
            super::web::error_coded(500, ErrorCode::WebServerInternal, &[])
        }
    })
}
fn too_many_ids(limit: usize) -> Box<Response> {
    map_error(WriteError::coded_with(ErrorCode::ReqIdsTooMany, [limit]))
}
fn bad() -> Box<Response> {
    Box::new(super::web::error_coded(
        400,
        ErrorCode::ReqInvalidArguments,
        &[],
    ))
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, Box<Response>> {
    v.get(key).and_then(Value::as_str).ok_or_else(bad)
}
fn optional(v: &Value, key: &str) -> Result<Option<String>, Box<Response>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        _ => Err(bad()),
    }
}
fn number(v: &Value, key: &str) -> Result<f64, Box<Response>> {
    v.get(key).and_then(Value::as_f64).ok_or_else(bad)
}
fn id_value(v: &Value) -> Result<i64, Box<Response>> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|i| *i > 0)
        .ok_or_else(bad)
}
fn id(v: &Value, key: &str) -> Result<i64, Box<Response>> {
    id_value(v.get(key).ok_or_else(bad)?)
}
fn ids(v: &Value) -> Result<Vec<i64>, Box<Response>> {
    let values = v.get("fileIds").and_then(Value::as_array).ok_or_else(bad)?;
    if values.len() > 500 {
        return Err(too_many_ids(500));
    }
    values.iter().map(id_value).collect()
}
fn labels(v: &Value) -> Result<Option<Vec<String>>, Box<Response>> {
    match v.get("labels") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(values)) if values.len() <= 500 => values
            .iter()
            .map(|label| label.as_str().map(str::to_string).ok_or_else(bad))
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        _ => Err(bad()),
    }
}
fn updates(v: &Value) -> Result<Vec<(i64, i64)>, Box<Response>> {
    let values = v.get("updates").and_then(Value::as_array).ok_or_else(bad)?;
    if values.len() > 500 {
        return Err(too_many_ids(500));
    }
    values
        .iter()
        .map(|u| {
            Ok((
                id(u, "fileId")?,
                u.get("position").and_then(Value::as_i64).ok_or_else(bad)?,
            ))
        })
        .collect()
}
fn encode<T: Serialize>(
    r: Result<web::Outcome<T>, WriteError>,
) -> Result<(Response, u64), Box<Response>> {
    let result = r.map_err(map_error)?;
    Ok((Json(result.value).into_response(), result.changes))
}
fn spool(a: &Value) -> Result<katalog_core::read::manager::FilamentSpoolDto, Box<Response>> {
    let value = a.get("spool").ok_or_else(bad)?;
    let object = value.as_object().ok_or_else(bad)?;
    const FIELDS: &[&str] = &[
        "id",
        "material",
        "manufacturer",
        "color",
        "location",
        "diameterMm",
        "originalWeightG",
        "remainingWeightG",
        "price",
        "imagePng",
        "colorHex",
        "colorHexes",
        "nozzleTempMin",
        "nozzleTempMax",
        "bedTempMin",
        "bedTempMax",
        "printSpeedMin",
        "printSpeedMax",
        "homeLocation",
        "unitId",
        "slotIndex",
        "kind",
    ];
    if object.keys().any(|k| !FIELDS.contains(&k.as_str())) {
        return Err(bad());
    }
    serde_json::from_value(value.clone()).map_err(|_| bad())
}
fn printer_details(
    a: &Value,
) -> Result<katalog_core::write::printers::PrinterDetails, Box<Response>> {
    let value = a.get("details").ok_or_else(bad)?;
    let object = value.as_object().ok_or_else(bad)?;
    const FIELDS: &[&str] = &[
        "manufacturer",
        "model",
        "nozzleMm",
        "nozzleMaterial",
        "bedXMm",
        "bedYMm",
        "bedZMm",
        "bedShape",
        "keepOuts",
    ];
    if object.keys().any(|k| !FIELDS.contains(&k.as_str())) {
        return Err(map_error(WriteError::coded(
            ErrorCode::PrinterDetailUnknown,
        )));
    }
    serde_json::from_value(value.clone()).map_err(|_| bad())
}
/// Optional `details` and `units` of `add_printer`; absent means a plain printer.
#[allow(clippy::type_complexity)]
fn printer_setup(
    a: &Value,
) -> Result<
    (
        Option<katalog_core::write::printers::PrinterDetails>,
        Vec<katalog_core::write::printers::NewUnit>,
    ),
    Box<Response>,
> {
    let details = match a.get("details") {
        None | Some(Value::Null) => None,
        Some(_) => Some(printer_details(a)?),
    };
    let units = match a.get("units") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| bad())?,
    };
    Ok((details, units))
}
fn manager_ids(a: &Value, key: &str) -> Result<Vec<i64>, Box<Response>> {
    a.get(key)
        .and_then(Value::as_array)
        .ok_or_else(bad)?
        .iter()
        .map(id_value)
        .collect()
}
fn slots(a: &Value) -> Result<Option<i64>, Box<Response>> {
    match a.get("slotCount") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(bad),
    }
}
pub(crate) fn removal_ids(args: &Value) -> Result<Vec<i64>, Box<Response>> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Args {
        file_ids: Vec<String>,
    }
    let invalid = || map_error(WriteError::coded(ErrorCode::InvalidCatalogId));
    let args: Args = serde_json::from_value(args.clone()).map_err(|_| invalid())?;
    if args.file_ids.len() > 200 {
        return Err(map_error(WriteError::coded_with(
            ErrorCode::ReqIdsTooMany,
            [200],
        )));
    }
    args.file_ids
        .into_iter()
        .map(|id| id_value(&Value::String(id)).map_err(|_| invalid()))
        .collect()
}
/// What a write needs besides the database. Only the rescan reads from disk.
pub(crate) struct ExecContext {
    pub source_roots: Vec<std::path::PathBuf>,
    pub db_path: std::path::PathBuf,
    pub roots: Vec<std::path::PathBuf>,
    pub limits: katalog_core::import::files::WebImportLimits,
    /// Reads STEP metadata in the isolated worker; a disabled one keeps STEP refused.
    pub step: std::sync::Arc<crate::step_worker::StepWorker>,
}
/// Test-only pause between reading the file and the write step, to prove that a slow scan
/// neither blocks other writers nor can overwrite a file that changed meanwhile. Only files
/// named `hold-*` pause, so unrelated parallel tests are unaffected.
#[cfg(test)]
pub(crate) mod rescan_hook {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    pub static HOLD: AtomicBool = AtomicBool::new(false);
    pub static REACHED: AtomicBool = AtomicBool::new(false);
    /// A fixed delay for files named `slow-*`, standing in for a long STEP read.
    pub static SLOW_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    pub fn after_parse(path: &std::path::Path) {
        if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("slow-"))
        {
            std::thread::sleep(std::time::Duration::from_millis(SLOW_MS.load(SeqCst)));
            return;
        }
        if !HOLD.load(SeqCst)
            || !path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("hold-"))
        {
            return;
        }
        REACHED.store(true, SeqCst);
        let start = std::time::Instant::now();
        while HOLD.load(SeqCst) && start.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
/// Reads and parses the file for a rescan without the write connection. It uses its own
/// read-only handle, so other writes keep running while a large model is parsed.
pub(crate) fn prepare_rescan(
    args: &Value,
    ctx: &ExecContext,
) -> Result<katalog_core::rescan::PreparedRescan, Box<Response>> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct RescanArgs {
        file_id: String,
    }
    let args = RescanArgs::deserialize(args).map_err(|_| bad())?;
    let file_id = id_value(&Value::String(args.file_id))?;
    let conn = katalog_core::db::open_read_only(&ctx.db_path).map_err(|_| {
        eprintln!("write error_kind=rescan_read_open");
        Box::new(super::web::error_coded(
            500,
            ErrorCode::WebServerInternal,
            &[],
        ))
    })?;
    let step = |file: &std::fs::File| step_metadata(&ctx.step, file);
    let reader = ctx
        .step
        .available()
        .then_some(&step as katalog_core::rescan::StepReader<'_>);
    let prepared = katalog_core::rescan::prepare_web_rescan_with(
        &conn, file_id, &ctx.roots, ctx.limits, reader,
    )
    .map_err(rescan_error)?;
    #[cfg(test)]
    rescan_hook::after_parse(prepared.canonical_path());
    Ok(prepared)
}
/// Wall time for one metadata read. With the scan place (1 s), a worker place (3 s) and write
/// place plus lock (5 s, counted after the read) the rescan answers within the 30 seconds of a
/// write request.
const STEP_RESCAN_WALL: std::time::Duration = std::time::Duration::from_secs(20);

/// STEP metadata from the worker. Like the desktop, a file OCCT itself declares unreadable gets
/// empty metadata and stays in the catalog. A worker that is busy, crashed, broke its protocol, or
/// ran out of time or memory says nothing about the file, so the rescan stops and the stored
/// dimensions stay as they are.
pub(crate) fn step_metadata(
    step: &crate::step_worker::StepWorker,
    file: &std::fs::File,
) -> Result<katalog_core::rescan::StepMetadata, katalog_core::rescan::RescanError> {
    use crate::step_worker::{Mode, WorkerError as W};
    use katalog_core::rescan::RescanError;
    let _slot = step
        .slot_within(std::time::Duration::from_secs(3))
        .map_err(|_| RescanError::StepUnavailable)?;
    match step.run(Mode::Metadata, file, STEP_RESCAN_WALL) {
        Ok(bytes) => {
            let meta: crate::step_worker::StepMetadata =
                serde_json::from_slice(&bytes).map_err(|_| RescanError::Invalid)?;
            Ok((meta.dimensions_mm, meta.volume_cm3, meta.object_count))
        }
        Err(W::NoGeometry | W::Unreadable) => Ok((None, None, None)),
        Err(W::TooLarge | W::TooComplex) => Err(RescanError::TooLarge),
        // Most likely a hostile or badly damaged file; refused without touching the record.
        Err(W::Crashed) => Err(RescanError::Invalid),
        Err(W::Protocol) => Err(RescanError::Failed("step_worker_protocol".into())),
        Err(W::Unavailable | W::NoIsolation | W::Busy) => Err(RescanError::StepUnavailable),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod step_metadata_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in worker: a shell script that ends the way a real worker might.
    fn fake_worker(
        dir: &std::path::Path,
        name: &str,
        body: &str,
    ) -> crate::step_worker::StepWorker {
        let exe = dir.join(name);
        std::fs::write(&exe, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::step_worker::StepWorker::with_exe(exe, crate::step_worker::Limits::default(), 1)
    }

    fn temp_dir() -> std::path::PathBuf {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let dir =
            std::env::temp_dir().join(format!("step-metadata-{:x}", u64::from_le_bytes(random)));
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    /// No free descriptor for the worker's copy of the input: that says nothing about the file,
    /// so the rescan must fail (and leave the record alone) instead of reporting empty metadata.
    /// Runs in a child copy of the test binary, because the descriptor limit is per process.
    #[test]
    fn running_out_of_descriptors_is_not_an_unreadable_file() {
        const CHILD: &str = "KATALOG_STEP_EMFILE_TEST_CHILD";
        if let Ok(dir) = std::env::var(CHILD) {
            let dir = std::path::PathBuf::from(dir);
            let worker = fake_worker(&dir, "never", "exit 0");
            let file = std::fs::File::open(dir.join("teil.step")).unwrap();
            let limit = libc::rlimit {
                rlim_cur: 64,
                rlim_max: 64,
            };
            // SAFETY: plain syscall with a valid pointer to a local struct.
            assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);
            let mut hold = Vec::new();
            while let Ok(f) = std::fs::File::open("/dev/null") {
                hold.push(f);
            }
            assert_eq!(
                worker.run(
                    crate::step_worker::Mode::Metadata,
                    &file,
                    std::time::Duration::from_secs(5)
                ),
                Err(crate::step_worker::WorkerError::Protocol)
            );
            let result = step_metadata(&worker, &file);
            drop(hold);
            assert!(
                matches!(result, Err(katalog_core::rescan::RescanError::Failed(_))),
                "{result:?}"
            );
            return;
        }
        let dir = temp_dir();
        std::fs::write(dir.join("teil.step"), b"ISO-10303-21;\n").unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "write::step_metadata_tests::running_out_of_descriptors_is_not_an_unreadable_file",
                "--nocapture",
            ])
            .env(CHILD, &dir)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn a_crashed_worker_keeps_the_stored_dimensions() {
        let dir = temp_dir();
        let step = dir.join("teil.step");
        std::fs::write(&step, b"ISO-10303-21;\nEND-ISO-10303-21;\n").unwrap();
        let db_path = dir.join("catalog.db");
        let id = {
            let conn = katalog_core::db::connect(&db_path).unwrap();
            let id =
                katalog_core::db::test_insert_minimal_file(&conn, step.to_str().unwrap(), None)
                    .unwrap();
            conn.execute(
                "UPDATE files SET file_type='stp', dimension_x_mm=10, dimension_y_mm=20, dimension_z_mm=30, volume_cm3=6, object_count=2 WHERE id=?1",
                [id],
            )
            .unwrap();
            id
        };
        let ctx = |worker| ExecContext {
            source_roots: Vec::new(),
            db_path: db_path.clone(),
            roots: vec![dir.clone()],
            limits: Default::default(),
            step: std::sync::Arc::new(worker),
        };
        let args = serde_json::json!({ "fileId": id.to_string() });
        let stored = || {
            let conn = katalog_core::db::connect(&db_path).unwrap();
            let file = katalog_core::db::get_file(&conn, id).unwrap().unwrap();
            (file.dimensions_mm, file.object_count)
        };
        // Signal, panic exit and an unplanned status all stop the rescan; whatever the caller
        // would have done with a prepared rescan, the record is not reached.
        for (name, body) in [
            ("segv", "kill -SEGV $$"),
            ("panic", "exit 101"),
            ("odd", "exit 3"),
        ] {
            let worker = fake_worker(&dir, name, body);
            match prepare_rescan(&args, &ctx(worker)) {
                Err(response) => assert_eq!(response.status(), 422, "{name}"),
                Ok(prepared) => {
                    let mut conn = katalog_core::db::connect(&db_path).unwrap();
                    let _ = apply_rescan(&mut conn, prepared);
                }
            }
            assert_eq!(stored(), (Some([10.0, 20.0, 30.0]), Some(2)), "{name}");
        }
        // The parser's own verdict "cannot read this" is the one case that clears them, as on
        // the desktop.
        let unreadable = fake_worker(
            &dir,
            "unreadable",
            &format!("exit {}", crate::step_worker::EXIT_UNREADABLE),
        );
        let prepared =
            prepare_rescan(&args, &ctx(unreadable)).unwrap_or_else(|r| panic!("{}", r.status()));
        let mut conn = katalog_core::db::connect(&db_path).unwrap();
        apply_rescan(&mut conn, prepared).unwrap_or_else(|r| panic!("{}", r.status()));
        assert_eq!(stored(), (None, None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
pub(crate) fn apply_rescan(
    c: &mut Connection,
    prepared: katalog_core::rescan::PreparedRescan,
) -> Result<(Response, u64), Box<Response>> {
    let dto = katalog_core::rescan::apply_web_rescan(c, prepared).map_err(rescan_error)?;
    Ok((Json(dto).into_response(), 1))
}
/// The client only names the catalog entry; the path stays server-side and no message carries it.
fn rescan_error(e: katalog_core::rescan::RescanError) -> Box<Response> {
    use katalog_core::rescan::RescanError::*;
    Box::new(match e {
        NotInCatalog | Missing(_) | Outside => super::web::error(404, "rescan_file_unavailable"),
        Unsupported => super::web::error(422, "rescan_file_unsupported"),
        StepUnavailable => super::web::error(422, "rescan_step_unavailable"),
        TooLarge => super::web::error(422, "rescan_file_too_large"),
        Invalid => super::web::error(422, "rescan_file_invalid"),
        Changed => super::web::error(409, "rescan_file_changed"),
        Failed(_) => {
            // The detail may be database text; only a fixed kind is logged.
            eprintln!("write error_kind=rescan_failed");
            super::web::error_coded(500, ErrorCode::WebServerInternal, &[])
        }
    })
}
pub(crate) fn execute(
    c: &mut Connection,
    cmd: &str,
    a: &Value,
    _ctx: &ExecContext,
) -> Result<(Response, u64), Box<Response>> {
    match cmd {
        "add_source_folder"
        | "remove_source_folder"
        | "reject_source_files"
        | "reset_rejected_source_files"
        | "set_source_check_on_start" => crate::source_dirs::write(c, &_ctx.source_roots, cmd, a)
            .map(|(value, changes)| (Json(value).into_response(), changes))
            .map_err(|e| Box::new(crate::source_dirs::response_error(e))),
        "set_sync_on_start" | "set_sync_auto_add" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct SyncArgs {
                enabled: bool,
            }
            let args = SyncArgs::deserialize(a).map_err(|_| bad())?;
            let key = if cmd == "set_sync_on_start" {
                katalog_core::disk_sync_settings::SETTING_ON_START
            } else {
                katalog_core::disk_sync_settings::SETTING_AUTO_ADD
            };
            // Each key stands alone; the interface decides how the two relate (2.11).
            katalog_core::disk_sync_settings::set_flag(c, key, args.enabled).map_err(|_| {
                Box::new(super::web::error_coded(
                    500,
                    ErrorCode::WebServerInternal,
                    &[],
                ))
            })?;
            Ok((Json(Value::Null).into_response(), 1))
        }
        "set_custom_image" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct ImageArgs<'a> {
                file_id: String,
                image_base64: &'a str,
            }
            // Borrowed: the Base64 text can be megabytes and must not be copied again.
            let args = ImageArgs::deserialize(a)
                .map_err(|_| map_error(WriteError::coded(ErrorCode::ReqInvalidArguments)))?;
            let file_id = id_value(&Value::String(args.file_id))?;
            encode(web::set_custom_image(c, file_id, args.image_base64))
        }
        // Needs the two-step flow in `write_invoke` (parse first, write later).
        "rescan_file_metadata" => Err(bad()),
        "remove_files_from_catalog" => encode(web::remove_files_from_catalog(c, &removal_ids(a)?)),
        "set_render_snapshot" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct SnapshotArgs<'a> {
                file_id: String,
                image_base64: &'a str,
            }
            let args = SnapshotArgs::deserialize(a)
                .map_err(|_| map_error(WriteError::coded(ErrorCode::ReqInvalidArguments)))?;
            let file_id = id_value(&Value::String(args.file_id))?;
            encode(web::set_render_snapshot(c, file_id, args.image_base64))
        }
        "add_filament_spool" => encode(web::add_filament_spool(c, spool(a)?)),
        "update_filament_spool" => {
            let s = spool(a)?;
            let id = id_value(&Value::String(s.id.clone()))?;
            encode(web::update_filament_spool(
                c,
                id,
                s,
                a["spool"]
                    .as_object()
                    .expect("validated spool")
                    .contains_key("imagePng"),
            ))
        }
        "set_spool_print_temperatures" => {
            if a.get("ids")
                .and_then(Value::as_array)
                .is_some_and(|ids| ids.len() > 500)
            {
                return Err(too_many_ids(500));
            }
            let input = serde_json::from_value(a.clone()).map_err(|_| bad())?;
            encode(
                katalog_core::write::manager::set_spool_print_temperatures(c, input)
                    .map(|changes| web::Outcome { value: (), changes }),
            )
        }
        "delete_filament_spool" => encode(web::delete_filament_spool(c, id(a, "spoolId")?)),
        "restock_filament_spool" => encode(web::restock_filament_spool(
            c,
            id(a, "templateId")?,
            a.get("count").and_then(Value::as_i64).ok_or_else(bad)?,
            number(a, "weight")?,
            match a.get("price") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_f64().ok_or_else(bad)?),
            },
            optional(a, "location")?,
        )),
        "consume_resin" => encode(web::consume_resin(
            c,
            id(a, "spoolId")?,
            number(a, "amountMl")?,
        )),
        "add_printer" => {
            let (details, units) = printer_setup(a)?;
            encode(web::add_printer_with_setup(
                c,
                text(a, "name")?,
                text(a, "holderName")?,
                optional(a, "kind")?.as_deref().unwrap_or("filament"),
                details,
                &units,
            ))
        }
        "set_printer_image" => {
            let printer = id(a, "printerId")?;
            let bytes = match a.get("imageBase64") {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) => Some(
                    katalog_core::write::printers::decode_printer_image(text).map_err(map_error)?,
                ),
                Some(_) => return Err(bad()),
            };
            encode(web::set_printer_image(c, printer, bytes.as_deref()))
        }
        "rename_printer" => encode(web::rename_printer(
            c,
            id(a, "printerId")?,
            text(a, "name")?,
        )),
        "update_printer_details" => encode(web::update_printer_details(
            c,
            id(a, "id")?,
            printer_details(a)?,
        )),
        "reorder_printers" => encode(web::reorder_printers(c, &manager_ids(a, "ids")?)),
        "delete_printer" => encode(web::delete_printer(c, id(a, "printerId")?)),
        "add_unit" => encode(web::add_unit(
            c,
            id(a, "printerId")?,
            text(a, "kind")?,
            text(a, "name")?,
            slots(a)?,
        )),
        "update_unit" => encode(web::update_unit(
            c,
            id(a, "unitId")?,
            text(a, "name")?,
            slots(a)?,
            optional(a, "kind")?.as_deref(),
        )),
        "delete_unit" => encode(web::delete_unit(c, id(a, "unitId")?)),
        "reorder_units" => encode(web::reorder_units(
            c,
            id(a, "printerId")?,
            &manager_ids(a, "unitIds")?,
        )),
        "load_spool" => encode(web::load_spool(
            c,
            id(a, "spoolId")?,
            id(a, "unitId")?,
            a.get("slotIndex").and_then(Value::as_i64).ok_or_else(bad)?,
        )),
        "unload_spool" => encode(web::unload_spool(
            c,
            id(a, "spoolId")?,
            optional(a, "location")?,
        )),

        "set_favorite" => encode(web::set_favorite(
            c,
            id(a, "fileId")?,
            a.get("favorite").and_then(Value::as_bool).ok_or_else(bad)?,
        )),
        "set_print_status" => encode(web::set_print_status(
            c,
            id(a, "fileId")?,
            text(a, "status")?,
        )),
        "set_auto_tagging" => encode(web::set_auto_tagging(
            c,
            a.get("enabled").and_then(Value::as_bool).ok_or_else(bad)?,
        )),
        "block_auto_tag" => encode(web::block_auto_tag(c, text(a, "tag")?)),
        "unblock_auto_tag" => encode(web::unblock_auto_tag(c, text(a, "tag")?)),
        "mark_file_viewed" => encode(web::mark_file_viewed(c, id(a, "fileId")?)),
        "add_tag" => encode(web::add_tag(c, id(a, "fileId")?, text(a, "tag")?)),
        "rename_tag" => encode(web::rename_tag(c, text(a, "source")?, text(a, "name")?)),
        "merge_tags" => encode(web::merge_tags(c, text(a, "source")?, text(a, "target")?)),
        "remove_tag" => encode(web::remove_tag(c, id(a, "fileId")?, text(a, "tag")?)),
        "set_source_url" => encode(web::set_source_url(
            c,
            id(a, "fileId")?,
            optional(a, "url")?,
        )),
        "set_license" => encode(web::set_license(
            c,
            &ids(a)?,
            optional(a, "license")?.as_deref(),
        )),
        "set_creator" => encode(web::set_creator(
            c,
            &ids(a)?,
            optional(a, "creator")?.as_deref(),
        )),
        "add_print_log_entry" => encode(web::add_print_log_entry(
            c,
            id(a, "fileId")?,
            text(a, "printedAt")?.into(),
            optional(a, "note")?,
            optional(a, "photoBase64")?,
        )),
        "delete_print_log_entry" => encode(web::delete_print_log_entry(c, id(a, "entryId")?)),
        "add_to_queue" => encode(web::add_to_queue(c, id(a, "fileId")?)),
        "remove_from_queue" => encode(web::remove_from_queue(c, id(a, "fileId")?)),
        "reorder_queue" => encode(web::reorder_queue(c, &updates(a)?)),
        "create_collection" => encode(web::create_collection(c, text(a, "name")?)),
        "rename_collection" => encode(web::rename_collection(
            c,
            id(a, "collectionId")?,
            text(a, "name")?,
        )),
        "delete_collection" => encode(web::delete_collection(c, id(a, "collectionId")?)),
        "add_files_to_collection" => encode(web::add_files_to_collection(
            c,
            id(a, "collectionId")?,
            &ids(a)?,
        )),
        "remove_file_from_collection" => encode(web::remove_file_from_collection(
            c,
            id(a, "collectionId")?,
            id(a, "fileId")?,
        )),
        "reorder_collection" => encode(web::reorder_collection(
            c,
            id(a, "collectionId")?,
            &updates(a)?,
        )),
        "create_bundle" => encode(web::create_bundle_with(
            c,
            text(a, "name")?,
            text(a, "kind")?,
            &ids(a)?,
            labels(a)?,
            match a.get("restore") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(flag)) => *flag,
                Some(_) => return Err(bad()),
            },
        )),
        "update_bundle" => encode(web::update_bundle(
            c,
            id(a, "bundleId")?,
            optional(a, "name")?.as_deref(),
            optional(a, "kind")?.as_deref(),
        )),
        "add_files_to_bundle" => encode(web::add_files_to_bundle(c, id(a, "bundleId")?, &ids(a)?)),
        "remove_files_from_bundle" => encode(web::remove_files_from_bundle(c, &ids(a)?)),
        "dissolve_bundle" => encode(web::dissolve_bundle(c, id(a, "bundleId")?)),
        "update_bundle_member" => encode(web::update_bundle_member(
            c,
            id(a, "fileId")?,
            optional(a, "label")?.as_deref(),
            match a.get("makeTitle") {
                None | Some(Value::Null) => None,
                Some(Value::Bool(flag)) => Some(*flag),
                Some(_) => return Err(bad()),
            },
        )),
        _ => Err(Box::new(super::web::error_coded(
            404,
            ErrorCode::WebCommandUnavailable,
            &[],
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bucket_allows_a_burst_then_refills_at_the_sustained_rate() {
        let mut bucket = Bucket::new(1000);
        for _ in 0..BUCKET_BURST {
            assert!(bucket.take(1000));
        }
        assert!(!bucket.take(1000), "an empty bucket refuses within the same second");
        // One second later exactly the sustained rate is available, not a full burst.
        for _ in 0..BUCKET_REFILL_PER_SECOND {
            assert!(bucket.take(1001));
        }
        assert!(!bucket.take(1001));
        // A long pause never banks more than one burst; a clock that runs backwards adds nothing.
        for _ in 0..BUCKET_BURST {
            assert!(bucket.take(9000));
        }
        assert!(!bucket.take(9000));
        assert!(!bucket.take(8000));
    }
    #[test]
    fn bucket_covers_a_selection_of_hundreds_when_a_client_waits_out_refusals() {
        // 4 workers send one request per model; the client retries after one second (Retry-After).
        let mut bucket = Bucket::new(0);
        let (mut now, mut done) = (0u64, 0u64);
        while done < 1000 {
            let mut refused = false;
            for _ in 0..4 {
                if bucket.take(now) { done += 1 } else { refused = true }
            }
            if refused { now += 1 }
        }
        assert!(now <= 40, "1000 models take {now} s");
    }
    #[test]
    fn sync_settings_are_plain_writes_not_file_operations() {
        // They only store a flag: no plan, budget or backup, and they work without KATALOG_FILE_OPS.
        for command in ["set_sync_on_start", "set_sync_auto_add"] {
            assert!(
                WRITE_COMMANDS.contains(&command) && !FILE_OPS_COMMANDS.contains(&command),
                "{command}"
            );
        }
    }
    #[test]
    fn audit_hash_uses_only_the_authenticated_cookie_name() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "cookie",
            "katalog_session=one; __Host-katalog_session=secure"
                .parse()
                .unwrap(),
        );
        let a = WriteAudit::new("set_favorite", &headers, "__Host-katalog_session", 100);
        headers.insert(
            "cookie",
            "katalog_session=two; __Host-katalog_session=secure"
                .parse()
                .unwrap(),
        );
        let b = WriteAudit::new("set_favorite", &headers, "__Host-katalog_session", 100);
        assert_eq!(a.session, b.session);
        headers.insert("cookie", "__Host-katalog_session=secure".parse().unwrap());
        assert_eq!(
            a.session,
            WriteAudit::new("set_favorite", &headers, "__Host-katalog_session", 100).session
        );
    }
}

#[cfg(test)]
mod filament_audit_tests {
    use super::*;
    #[test]
    fn restock_and_consume_are_audited_with_their_row_count() {
        let headers = HeaderMap::new();
        for command in ["restock_filament_spool", "consume_resin"] {
            let audit = WriteAudit::new(command, &headers, "katalog_session", 1);
            let progress = WriteProgress::default();
            progress.changes.store(3, Ordering::Relaxed);
            let line = progress.line(&audit);
            assert!(
                line.contains(&format!("command={command}")) && line.contains("changes=3"),
                "{line}"
            );
        }
    }
}

#[cfg(test)]
mod auto_tag_audit_tests {
    use super::*;
    #[test]
    fn block_and_unblock_are_audited_with_their_row_count() {
        let headers = HeaderMap::new();
        for command in ["block_auto_tag", "unblock_auto_tag"] {
            let audit = WriteAudit::new(command, &headers, "katalog_session", 1);
            let progress = WriteProgress::default();
            progress.changes.store(1, Ordering::Relaxed);
            let line = progress.line(&audit);
            assert!(
                line.contains(&format!("command={command}")) && line.contains("changes=1"),
                "{line}"
            );
        }
    }
}

#[cfg(test)]
mod coded_error_tests {
    use super::*;
    use katalog_core::error_code::ErrorCode;

    #[test]
    fn coded_write_errors_map_to_their_status() {
        let invalid = map_error(WriteError::coded(ErrorCode::InvalidCatalogId));
        assert_eq!(invalid.status(), 422);
        let missing = map_error(WriteError::coded_not_found(ErrorCode::FolderNotFound));
        assert_eq!(missing.status(), 404);
    }

    async fn body(response: Response) -> (u16, String) {
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    /// The limit travels as data; the sentence around it belongs to the interface.
    #[tokio::test]
    async fn too_many_ids_answer_422_with_the_limit() {
        let many: Vec<String> = (1..=501).map(|n| n.to_string()).collect();
        let rejected = ids(&serde_json::json!({"fileIds": many})).unwrap_err();
        let (status, text) = body(*rejected).await;
        assert_eq!(status, 422);
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"message": "reqIdsTooMany", "expected": true, "params": ["500"]})
        );
    }

    /// A server fault is one fixed code: nothing of the error that caused it, such
    /// as a path or a database text, reaches the client.
    #[tokio::test]
    async fn server_faults_carry_no_text_of_their_cause() {
        let cause = "unable to open /srv/secret/catalog.db: disk I/O error";
        let (status, text) = body(*map_error(WriteError::Other {
            message: cause.into(),
            kind: "db",
        }))
        .await;
        assert_eq!(status, 500);
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            serde_json::json!({"message": "webServerInternal", "expected": false})
        );
        assert!(
            !text.contains("/srv/secret") && !text.contains("disk I/O"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn a_busy_write_gate_answers_with_its_code_and_a_retry_hint() {
        let response = retry(503);
        assert_eq!(response.headers()["retry-after"], "1");
        let (status, text) = body(response).await;
        assert_eq!(status, 503);
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["message"],
            "webWriteBusy"
        );
    }
}

#[cfg(test)]
mod printer_geometry_dto_tests {
    use super::*;
    #[test]
    fn printer_geometry_fields_reach_the_shared_validator() {
        let args = serde_json::json!({"details": {
            "bedShape": "circle", "bedXMm": 200.0, "bedYMm": 200.0,
            "keepOuts": [{"name": "clip", "outline": [[-10.0,0.0],[0.0,0.0],[0.0,10.0]]}]
        }});
        let details = printer_details(&args).unwrap();
        assert_eq!(details.bed_shape, "circle");
        assert_eq!(details.nozzle_material, "unknown");
        let hard = printer_details(&serde_json::json!({"details":{"nozzleMaterial":"ruby"}})).unwrap();
        assert_eq!(hard.nozzle_material, "ruby");
        assert_eq!(details.keep_outs.len(), 1);
        katalog_core::write::printers::validate_printer_details(&details).unwrap();
        assert!(printer_details(&serde_json::json!({"details":{"unknown":true}})).is_err());
    }
}
