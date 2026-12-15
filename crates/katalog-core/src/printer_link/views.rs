//! What the UI sees of the printer connection: the serialized shapes (camelCase
//! JSON) and the database-only logic behind the commands (open prints with
//! suggestions, preview, confirmation, thumbnail plan). No framework types:
//! errors are plain strings, the caller maps them to its own error type.

use crate::printer_link::sync::unix_now;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::printer_link as store;
use crate::printer_link::booking::{self, Decision};
use crate::printer_link::matching::{best_match, Candidate, MatchKind};

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PrinterConnectionDto {
    pub printer_id: String,
    pub kind: String,
    pub address: String,
    pub base_url: Option<String>,
    pub remote_version: Option<String>,
    pub connected_since: f64,
    pub last_synced_at: Option<f64>,
    pub last_error: Option<String>,
    pub error_since: Option<f64>,
    pub paused: bool,
    pub clock_offset_s: f64,
    /// Failed attempts in a row.
    pub failures: i64,
    /// Whether a key is stored. The key itself never leaves the database layer.
    pub has_api_key: bool,
    /// `ok`, `reconnecting`, `offline`, `error` or `paused` (`printer_link::status`).
    pub status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResultDto {
    pub ok: bool,
    pub error: Option<String>,
    pub connection: Option<PrinterConnectionDto>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModelMatchDto {
    pub file_id: String,
    pub file_name: String,
    pub sure: bool,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OpenPrinterJobDto {
    pub id: String,
    pub printer_id: String,
    pub printer_name: String,
    pub file_name: String,
    pub outcome: String,
    pub raw_status: String,
    pub ended_at: f64,
    pub print_duration_s: f64,
    pub used_mm: f64,
    pub partial_percent: Option<u8>,
    pub material: Option<String>,
    pub has_thumbnail: bool,
    pub suggested_spool_id: Option<String>,
    pub grams: Option<f64>,
    pub material_mismatch: bool,
    pub deductions: Vec<DeductionDto>,
    pub missing_g: f64,
    pub model_match: Option<ModelMatchDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<SlotDto>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SlotDto {
    pub material: Option<String>,
    pub color: Option<String>,
    pub suggested_spool_id: Option<String>,
    #[serde(flatten)]
    pub preview: JobPreviewDto,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum PreviewResult {
    Single(JobPreviewDto),
    Slots(Vec<JobPreviewDto>),
    Batch(Vec<Vec<JobPreviewDto>>),
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct JobPreviewDto {
    pub grams: f64,
    pub material_mismatch: bool,
    pub deductions: Vec<DeductionDto>,
    pub missing_g: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobDecisionDto {
    pub job_id: String,
    pub spool_id: Option<String>,
    pub slot_spool_ids: Option<Vec<Option<String>>>,
    pub file_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmResultDto {
    pub confirmed: usize,
    pub failed: usize,
}

/// Parses an ID the UI sends as a string.
pub fn parse_id(value: &str, what: &str) -> Result<i64, String> {
    value.parse().map_err(|_| format!("ungueltige {what}-ID"))
}

pub fn connection_dto(c: store::PrinterConnectionRecord) -> PrinterConnectionDto {
    let status = crate::printer_link::status::connection_status(&c, unix_now())
        .as_str()
        .to_string();
    PrinterConnectionDto {
        printer_id: c.printer_id.to_string(),
        kind: c.kind,
        address: c.address,
        base_url: c.base_url,
        remote_version: c.remote_version,
        connected_since: c.connected_since,
        last_synced_at: c.last_synced_at,
        last_error: c.last_error,
        error_since: c.error_since,
        paused: c.paused,
        clock_offset_s: c.clock_offset_s,
        failures: c.failures,
        has_api_key: c.has_api_key,
        status,
    }
}

pub fn list_printer_connections(conn: &Connection) -> Result<Vec<PrinterConnectionDto>, String> {
    Ok(store::list_connections(conn)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(connection_dto)
        .collect())
}

pub fn list_open_printer_jobs(conn: &Connection) -> Result<Vec<OpenPrinterJobDto>, String> {
    let jobs = store::list_open_jobs(conn).map_err(|e| e.to_string())?;
    if jobs.is_empty() {
        return Ok(Vec::new());
    }
    // Models only: a G-code or resin entry of the catalog would win by name and take the print away
    // from the model.
    let candidates: Vec<Candidate> =
        crate::slicer_report::model_candidates(conn).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(jobs.len());
    for j in jobs {
        let printer_name: String = conn
            .query_row(
                "SELECT name FROM printers WHERE id = ?1",
                [j.printer_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let (suggested, preview, slots) = if j.slots.is_empty() {
            let id = booking::suggest_spool(conn, j.printer_id).map_err(|e| e.to_string())?;
            (
                id,
                id.map(|id| job_preview(conn, &j, id)).transpose()?,
                Vec::new(),
            )
        } else {
            let ids = booking::suggest_slots(conn, j.printer_id, j.slots.len())
                .map_err(|e| e.to_string())?;
            let plans = booking::plan_rows(conn, &j, &ids).map_err(|e| e.to_string())?;
            let slots = j
                .slots
                .iter()
                .zip(ids)
                .zip(plans)
                .map(|((slot, id), plan)| SlotDto {
                    material: slot.material.clone(),
                    color: slot.color.clone(),
                    suggested_spool_id: id.map(|id| id.to_string()),
                    preview: preview_dto(plan),
                })
                .collect();
            (None, None, slots)
        };
        // A report the user confirmed names the model by the sliced file, no guessing from the name.
        let confirmed = crate::db::slicer_reports::confirmed_model_for_name(conn, &j.file_name)
            .map_err(|e| e.to_string())?;
        let model_match = match confirmed {
            Some((file_id, file_name)) => Some(ModelMatchDto {
                file_id: file_id.to_string(),
                file_name,
                sure: true,
            }),
            None => best_match(&j.file_name, &candidates).map(|m| ModelMatchDto {
                file_id: m.file_id.to_string(),
                file_name: m.file_name,
                sure: m.kind == MatchKind::Sure,
            }),
        };
        out.push(OpenPrinterJobDto {
            id: j.id.to_string(),
            printer_id: j.printer_id.to_string(),
            printer_name,
            partial_percent: if j.outcome == "partial" {
                booking::partial_percent(j.used_mm, j.slicer_total_mm)
            } else {
                None
            },
            file_name: j.file_name,
            outcome: j.outcome,
            raw_status: j.raw_status,
            ended_at: j.ended_at,
            print_duration_s: j.print_duration_s,
            used_mm: j.used_mm,
            material: j.material,
            has_thumbnail: j.thumbnail_path.is_some(),
            suggested_spool_id: suggested.map(|s| s.to_string()),
            grams: if slots.is_empty() {
                preview.as_ref().map(|p| p.grams)
            } else {
                Some(crate::db::printers::round_tenth(
                    slots.iter().map(|s| s.preview.grams).sum(),
                ))
            },
            material_mismatch: preview.as_ref().is_some_and(|p| p.material_mismatch),
            missing_g: preview.as_ref().map_or(0.0, |p| p.missing_g),
            deductions: preview.map(|p| p.deductions).unwrap_or_default(),
            model_match,
            slots,
        });
    }
    Ok(out)
}

pub fn preview_printer_job(
    conn: &Connection,
    job_id: &str,
    spool_id: &str,
) -> Result<JobPreviewDto, String> {
    let job = store::get_job(conn, parse_id(job_id, "Druck")?)
        .map_err(|e| e.to_string())?
        .ok_or("Druck nicht gefunden")?;
    let spool_id = parse_id(spool_id, "Spulen")?;
    job_preview(conn, &job, spool_id)
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeductionDto {
    pub spool_id: String,
    pub grams: f64,
}

fn job_preview(
    conn: &Connection,
    job: &store::PrinterJobRecord,
    spool_id: i64,
) -> Result<JobPreviewDto, String> {
    let mut plans = booking::plan_rows(conn, job, &[Some(spool_id)]).map_err(|e| e.to_string())?;
    Ok(preview_dto(plans.remove(0)))
}

fn parse_slots(ids: &[Option<String>]) -> Result<Vec<Option<i64>>, String> {
    if ids.len() > super::MAX_SLOTS {
        return Err("Ungültige Fachanzahl".into());
    }
    ids.iter()
        .map(|id| id.as_deref().map(|s| parse_id(s, "Spulen")).transpose())
        .collect()
}

pub fn preview_slots(
    conn: &Connection,
    job_id: &str,
    ids: &[Option<String>],
) -> Result<Vec<JobPreviewDto>, String> {
    let job = store::get_job(conn, parse_id(job_id, "Druck")?)
        .map_err(|e| e.to_string())?
        .ok_or("Druck nicht gefunden")?;
    let plans = booking::plan_rows(conn, &job, &parse_slots(ids)?).map_err(|e| e.to_string())?;
    Ok(plans.into_iter().map(preview_dto).collect())
}

fn preview_dto(plan: booking::BookingPlan) -> JobPreviewDto {
    JobPreviewDto {
        grams: plan.grams,
        missing_g: plan.missing_g,
        deductions: plan
            .parts
            .into_iter()
            .map(|part| DeductionDto {
                spool_id: part.spool_id.to_string(),
                grams: part.grams,
            })
            .collect(),
        material_mismatch: plan.mismatch,
    }
}

/// Gate before the connection test: if the printer connection is off, not a
/// single packet goes to a printer, not even for the test. `Some(...)` = return the
/// result directly, `None` = continue. Resin printers and unknown IDs give an
/// error before anything goes to the network.
pub fn test_printer_connection_gate(
    conn: &Connection,
    printer_id: i64,
) -> Result<Option<TestResultDto>, String> {
    crate::db::printers::ensure_filament_printer(conn, printer_id).map_err(|e| e.to_string())?;
    if store::printer_link_enabled(conn).map_err(|e| e.to_string())? {
        Ok(None)
    } else {
        Ok(Some(TestResultDto {
            ok: false,
            error: Some("disabled".into()),
            connection: None,
        }))
    }
}

fn parse_decisions(decisions: &[JobDecisionDto]) -> Result<Vec<Decision>, String> {
    decisions
        .iter()
        .map(|d| {
            Ok(Decision {
                job_id: parse_id(&d.job_id, "Druck")?,
                spool_ids: match (&d.spool_id, &d.slot_spool_ids) {
                    (Some(id), None) => vec![Some(parse_id(id, "Spulen")?)],
                    (None, Some(ids)) => parse_slots(ids)?,
                    _ => return Err("Ungültige Spulenauswahl".into()),
                },
                file_id: d
                    .file_id
                    .as_deref()
                    .map(|f| parse_id(f, "Modell"))
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, String>>()
}

pub fn preview_batch(
    conn: &Connection,
    decisions: &[JobDecisionDto],
) -> Result<Vec<Vec<JobPreviewDto>>, String> {
    let mut stock = std::collections::HashMap::new();
    parse_decisions(decisions)?
        .into_iter()
        .map(|d| {
            let job = store::get_job(conn, d.job_id)
                .map_err(|e| e.to_string())?
                .filter(|j| j.state == "open")
                .ok_or("Druck nicht gefunden")?;
            let plans = booking::plan_with_stock(conn, &job, &d.spool_ids, &mut stock)
                .map_err(|e| e.to_string())?;
            Ok(plans.into_iter().map(preview_dto).collect())
        })
        .collect()
}

#[test]
fn rejects_oversized_slot_selections() {
    assert!(parse_slots(&vec![None; 16]).is_ok());
    assert!(parse_slots(&vec![None; 17]).is_err());
}

/// `decided_at` is the timestamp (RFC 3339) stored with every decision.
pub fn confirm_printer_jobs(
    conn: &mut Connection,
    decisions: Vec<JobDecisionDto>,
    decided_at: &str,
) -> Result<ConfirmResultDto, String> {
    let parsed = parse_decisions(&decisions)?;
    let (confirmed, failed) = booking::confirm_many(conn, &parsed, decided_at);
    Ok(ConfirmResultDto { confirmed, failed })
}

/// Decides without network access whether a thumbnail may be fetched: `None` if
/// the switch is off, the print/path/connection is missing or the connection is
/// paused (only a new connection test lifts that).
pub fn thumbnail_fetch_plan(
    conn: &Connection,
    job_id: &str,
) -> Result<Option<(store::PrinterConnectionRecord, String)>, String> {
    let jid = parse_id(job_id, "Druck")?;
    if !store::printer_link_enabled(conn).map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let Some(job) = store::get_job(conn, jid).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(path) = job.thumbnail_path else {
        return Ok(None);
    };
    let Some(c) = store::get_connection(conn, job.printer_id).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    if c.paused {
        return Ok(None);
    }
    Ok(Some((c, path)))
}

/// Upper limit of thumbnail fetches running at once. Each one opens its own
/// HTTP client (threads, sockets); hundreds in parallel exhaust the process's
/// file handles.
pub const MAX_CONCURRENT_THUMBNAIL_FETCHES: usize = 4;

/// Counting semaphore on std primitives; the slot is returned on drop, so also
/// when the fetch fails or panics.
pub struct FetchLimiter {
    running: std::sync::Mutex<usize>,
    freed: std::sync::Condvar,
    max: usize,
}

pub struct FetchSlot<'a>(&'a FetchLimiter);

impl FetchLimiter {
    pub const fn new(max: usize) -> Self {
        FetchLimiter {
            running: std::sync::Mutex::new(0),
            freed: std::sync::Condvar::new(),
            max,
        }
    }

    /// Blocks until a slot is free. Only call from a blocking thread.
    pub fn acquire(&self) -> FetchSlot<'_> {
        // A poisoned lock only means another holder panicked; the counter stays valid.
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= self.max {
            running = self.freed.wait(running).unwrap_or_else(|e| e.into_inner());
        }
        *running += 1;
        FetchSlot(self)
    }
}

impl Drop for FetchSlot<'_> {
    fn drop(&mut self) {
        let mut running = self.0.running.lock().unwrap_or_else(|e| e.into_inner());
        *running -= 1;
        self.0.freed.notify_one();
    }
}

pub static THUMBNAIL_FETCHES: FetchLimiter = FetchLimiter::new(MAX_CONCURRENT_THUMBNAIL_FETCHES);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_limiter_never_exceeds_its_maximum_and_frees_slots_on_panic() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let limiter = Arc::new(FetchLimiter::new(3));
        let current = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = std::sync::mpsc::channel();
        for i in 0..12 {
            let (limiter, current, peak, tx) =
                (limiter.clone(), current.clone(), peak.clone(), tx.clone());
            std::thread::spawn(move || {
                let result = std::panic::catch_unwind(|| {
                    let _slot = limiter.acquire();
                    let now = current.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    current.fetch_sub(1, Ordering::SeqCst);
                    if i % 4 == 0 {
                        panic!("fetch failed");
                    }
                });
                let _ = tx.send(result.is_err());
            });
        }
        drop(tx);
        // Do not join blocked workers: a leaked slot must fail within a bounded time.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut panics = 0;
        for _ in 0..12 {
            let result =
                rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()));
            assert!(
                result.is_ok(),
                "slots were not released: workers did not finish within 5 seconds"
            );
            panics += usize::from(result.unwrap());
        }
        assert_eq!(panics, 3);
        assert!(
            peak.load(Ordering::SeqCst) <= 3,
            "peak {}",
            peak.load(Ordering::SeqCst)
        );
        assert_eq!(
            *limiter.running.lock().unwrap_or_else(|e| e.into_inner()),
            0
        );
    }

    #[test]
    fn dto_json_keys_are_camel_case() {
        let value = serde_json::to_value(ConfirmResultDto {
            confirmed: 1,
            failed: 2,
        })
        .unwrap();
        assert_eq!(value, serde_json::json!({"confirmed": 1, "failed": 2}));
        let value = serde_json::to_value(JobPreviewDto {
            grams: 1.5,
            deductions: vec![DeductionDto {
                spool_id: "2".into(),
                grams: 1.0,
            }],
            missing_g: 0.5,
            material_mismatch: true,
        })
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({"grams": 1.5, "materialMismatch": true, "deductions": [{"spoolId": "2", "grams": 1.0}], "missingG": 0.5})
        );
        let decision: JobDecisionDto =
            serde_json::from_str(r#"{"jobId":"1","spoolId":"2","fileId":null}"#).unwrap();
        assert_eq!(
            (
                decision.job_id.as_str(),
                decision.spool_id.as_deref(),
                decision.file_id
            ),
            ("1", Some("2"), None)
        );
    }

    #[test]
    fn invalid_ids_give_the_known_message() {
        assert_eq!(
            parse_id("x", "Druck"),
            Err("ungueltige Druck-ID".to_string())
        );
        assert_eq!(parse_id("12", "Druck"), Ok(12));
    }
}
