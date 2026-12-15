//! Deduction: compute grams, check spool/material, confirm/ignore.

use std::collections::HashMap;
use std::f64::consts::PI;

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::error::DbError;
use crate::db::models::NewPrintLogEntry;
use crate::db::printer_link::{get_job, mark_job_confirmed, mark_job_ignored, PrinterJobRecord};
use crate::db::printers::round_tenth;
use crate::error_code::ErrorCode;

/// First word in lowercase: "PLA Matt" -> "pla", "PETG-CF" -> "petg".
pub fn normalize_material(m: &str) -> String {
    m.trim()
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || c == '-' || c == ';' || c == '+')
        .next()
        .unwrap_or("")
        .to_string()
}

pub fn density_g_cm3(material: &str) -> f64 {
    match normalize_material(material).as_str() {
        "pla" => 1.24,
        "petg" => 1.27,
        "abs" => 1.04,
        "asa" => 1.07,
        "tpu" => 1.21,
        "pa" => 1.14,
        "pc" => 1.20,
        _ => 1.24,
    }
}

/// Usage in grams, rounded to 0.1 g. Prefers the slicer values (weight x
/// extruded / estimated length), otherwise length x cross-section x density.
pub fn grams(
    used_mm: f64,
    slicer_total_mm: Option<f64>,
    slicer_weight_g: Option<f64>,
    spool_diameter_mm: f64,
    spool_material: &str,
) -> f64 {
    let raw = match (slicer_weight_g, slicer_total_mm) {
        (Some(w), Some(t)) if w > 0.0 && t > 0.0 => w * (used_mm / t),
        _ => {
            let r = spool_diameter_mm / 2.0;
            used_mm * PI * r * r * density_g_cm3(spool_material) / 1000.0
        }
    };
    round_tenth(raw.max(0.0))
}

pub fn partial_percent(used_mm: f64, slicer_total_mm: Option<f64>) -> Option<u8> {
    slicer_total_mm
        .filter(|t| *t > 0.0)
        .map(|t| (used_mm / t * 100.0).round().clamp(0.0, 100.0) as u8)
}

pub fn materials_match(job_material: Option<&str>, spool_material: &str) -> bool {
    match job_material {
        None => true,
        Some(m) => normalize_material(m) == normalize_material(spool_material),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub job_id: i64,
    pub spool_ids: Vec<Option<i64>>,
    pub file_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpoolInfo {
    pub diameter_mm: f64,
    pub material: String,
    pub remaining_weight_g: f64,
}

/// First nonempty spool in slot order, falling back to the first occupied slot.
pub fn suggest_spool(conn: &Connection, printer_id: i64) -> Result<Option<i64>, DbError> {
    Ok(conn
        .query_row(
            "SELECT s.id FROM filament_spools s JOIN material_units u ON s.unit_id = u.id
             WHERE u.printer_id = ?1 AND s.kind = 'filament' AND u.kind <> 'resin_vat'
             ORDER BY (s.remaining_weight_g > 0) DESC, u.position, u.id, s.slot_index LIMIT 1",
            params![printer_id],
            |r| r.get(0),
        )
        .optional()?)
}

pub(super) fn suggest_slots(
    conn: &Connection,
    printer_id: i64,
    count: usize,
) -> Result<Vec<Option<i64>>, DbError> {
    let unit: Option<i64> = conn
        .query_row(
            "SELECT id FROM material_units WHERE printer_id = ?1 AND kind <> 'resin_vat'
         AND slot_count >= ?2 ORDER BY position, id LIMIT 1",
            params![printer_id, count as i64],
            |r| r.get(0),
        )
        .optional()?;
    let mut ids = vec![None; count];
    let mut stmt = conn.prepare(
        "SELECT s.id, s.slot_index FROM filament_spools s JOIN material_units u ON s.unit_id = u.id
         WHERE u.printer_id = ?1 AND s.kind = 'filament' AND u.kind <> 'resin_vat'
           AND (?2 IS NULL OR (u.id = ?2 AND s.slot_index < ?3))
         ORDER BY (s.remaining_weight_g > 0) DESC, u.position, u.id, s.slot_index",
    )?;
    let mut rows = stmt.query(params![printer_id, unit, count as i64])?;
    for i in 0..count {
        let Some(row) = rows.next()? else { break };
        let index = if unit.is_some() {
            row.get::<_, i64>(1)? as usize
        } else {
            i
        };
        if let Some(id) = ids.get_mut(index) {
            *id = Some(row.get(0)?);
        }
    }
    Ok(ids)
}

/// Spool data for the deduction. Resin bottles are not spools for the printer
/// connection: they get `None`, like an unknown ID - `ensure_filament` returns the
/// matching message first.
pub fn spool_info(conn: &Connection, spool_id: i64) -> Result<Option<SpoolInfo>, DbError> {
    Ok(conn
        .query_row(
            "SELECT diameter_mm, material, remaining_weight_g FROM filament_spools WHERE id = ?1 AND kind = 'filament'",
            params![spool_id],
            |r| Ok(SpoolInfo { diameter_mm: r.get(0)?, material: r.get(1)?, remaining_weight_g: r.get(2)? }),
        )
        .optional()?)
}

/// Rejects a resin bottle as deduction target (the printer connection only knows
/// filament). An unknown ID passes - `spool_info` reports that.
pub fn ensure_filament(conn: &Connection, spool_id: i64) -> Result<(), DbError> {
    let kind: Option<String> = conn
        .query_row(
            "SELECT kind FROM filament_spools WHERE id = ?1",
            params![spool_id],
            |r| r.get(0),
        )
        .optional()?;
    if kind.as_deref() == Some("resin") {
        return Err(DbError::Other(
            "Resin kann nicht über die Druckeranbindung abgebucht werden".into(),
        ));
    }
    Ok(())
}

pub fn log_note(printer_name: &str, grams: f64, outcome: &str, percent: Option<u8>) -> String {
    let base = format!("{printer_name} · {grams:.1} g");
    match (outcome, percent) {
        ("completed", _) => base,
        (_, Some(p)) => format!("{base} · {p} %"),
        (_, None) => format!("{base} · ✕"),
    }
}

fn rfc3339_from_unix(secs: f64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(secs as i64, 0)
        .map(|d| d.to_rfc3339())
        .unwrap_or_default()
}

pub(super) struct Deduction {
    pub spool_id: i64,
    pub grams: f64,
    rest: f64,
}

pub(super) struct BookingPlan {
    pub grams: f64,
    pub parts: Vec<Deduction>,
    pub missing_g: f64,
    pub mismatch: bool,
}

impl BookingPlan {
    fn take(&mut self, spool_id: i64, available: f64) {
        let grams = self.missing_g.min(available.max(0.0));
        if grams == 0.0 {
            return;
        }
        self.parts.push(Deduction {
            spool_id,
            grams,
            rest: round_tenth((available - grams).max(0.0)),
        });
        self.missing_g = round_tenth(self.missing_g - grams);
    }
}

/// Preview and confirmation use the same stock order. Confirmation plans again
/// inside its transaction, since another booking may have used some of the stock.
pub(super) fn plan_rows(
    conn: &Connection,
    job: &PrinterJobRecord,
    ids: &[Option<i64>],
) -> Result<Vec<BookingPlan>, DbError> {
    plan_with_stock(conn, job, ids, &mut HashMap::new())
}

pub(super) fn plan_with_stock(
    conn: &Connection,
    job: &PrinterJobRecord,
    ids: &[Option<i64>],
    stock: &mut HashMap<i64, f64>,
) -> Result<Vec<BookingPlan>, DbError> {
    if ids.len() > super::MAX_SLOTS || ids.len() != job.slots.len().max(1) {
        return Err(DbError::Other("Ungültige Fachanzahl".into()));
    }
    // A previous row may already have used this spool, including as a replacement.
    let mut plans = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let slot = job.slots.get(i);
        let spool = id
            .map(|id| {
                ensure_filament(conn, id)?;
                spool_info(conn, id)?.ok_or_else(|| DbError::Other("Spule nicht gefunden".into()))
            })
            .transpose()?;
        let amount = if let Some(slot) = slot {
            // Slicer weights describe the whole print. Scale them by actual extrusion like the total.
            round_tenth(slot.grams * super::slot_ratio(job.used_mm, job.slicer_total_mm))
        } else if let Some(spool) = &spool {
            grams(
                job.used_mm,
                job.slicer_total_mm,
                job.slicer_weight_g,
                spool.diameter_mm,
                &spool.material,
            )
        } else {
            return Err(DbError::Other("Spule fehlt".into()));
        };
        if !amount.is_finite() || amount < 0.0 {
            return Err(DbError::Other("Ungültiges Filamentgewicht".into()));
        }
        let material = slot.map_or(job.material.as_deref(), |s| s.material.as_deref());
        let mismatch = spool
            .as_ref()
            .is_some_and(|s| !materials_match(material, &s.material));
        let mut plan = BookingPlan {
            grams: amount,
            parts: Vec::new(),
            missing_g: 0.0,
            mismatch,
        };
        if let (Some(id), Some(spool)) = (id, spool) {
            plan.missing_g = amount;
            plan.take(
                id,
                stock.get(&id).copied().unwrap_or(spool.remaining_weight_g),
            );
            if plan.missing_g > 0.0 {
                plan.transfer(conn, job.printer_id, id, stock)?;
            }
            for part in &plan.parts {
                stock.insert(part.spool_id, part.rest);
            }
        }
        plans.push(plan);
    }
    Ok(plans)
}

impl BookingPlan {
    fn transfer(
        &mut self,
        conn: &Connection,
        printer_id: i64,
        spool_id: i64,
        stock: &HashMap<i64, f64>,
    ) -> Result<(), DbError> {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.remaining_weight_g, s.color_hexes, chosen.color_hexes
             FROM filament_spools s JOIN filament_spools chosen ON chosen.id = ?1
             LEFT JOIN material_units u ON u.id = s.unit_id
             WHERE s.id <> chosen.id AND s.kind = 'filament' AND s.remaining_weight_g > 0
               AND s.manufacturer IS chosen.manufacturer AND s.material = chosen.material
               AND s.diameter_mm = chosen.diameter_mm AND s.color IS chosen.color
               AND s.color_hex IS chosen.color_hex COLLATE NOCASE
               AND (s.unit_id IS NULL OR (u.printer_id = ?2 AND u.kind <> 'resin_vat'))
             ORDER BY CASE WHEN s.unit_id = chosen.unit_id THEN 0
                           WHEN u.printer_id = ?2 THEN 1 ELSE 2 END,
                      u.position, u.id, s.slot_index, s.id",
        )?;
        let mut rows = stmt.query(params![spool_id, printer_id])?;
        while self.missing_g > 0.0 {
            let Some(row) = rows.next()? else { break };
            let pattern = |raw: Option<String>| {
                crate::db::printers::color_list_from_json(raw.as_deref())
                    .into_iter()
                    .map(|hex| hex.to_ascii_lowercase())
                    .collect::<Vec<_>>()
            };
            if pattern(row.get(2)?) != pattern(row.get(3)?) {
                continue;
            }
            let id = row.get(0)?;
            self.take(id, stock.get(&id).copied().unwrap_or(row.get(1)?));
        }
        Ok(())
    }
}

/// Books an open print in ONE transaction. Returns the grams.
pub fn confirm_job(conn: &mut Connection, d: &Decision, decided_at: &str) -> Result<f64, DbError> {
    let tx = conn.transaction()?;
    let job = get_job(&tx, d.job_id)?
        .filter(|j| j.state == "open")
        .ok_or_else(|| DbError::Other("Druck ist nicht mehr offen".into()))?;
    let plans = plan_rows(&tx, &job, &d.spool_ids)?;
    let first = d
        .spool_ids
        .iter()
        .zip(&plans)
        .find_map(|(id, plan)| {
            id.as_ref()
                .filter(|_| job.slots.is_empty() || plan.grams > 0.0)
        })
        .ok_or_else(|| DbError::Other("Spule fehlt".into()))?;
    let g = round_tenth(
        plans
            .iter()
            .zip(&d.spool_ids)
            .filter(|(_, id)| id.is_some())
            .map(|(p, _)| p.grams)
            .sum(),
    );
    for part in plans.into_iter().flat_map(|p| p.parts) {
        tx.execute(
            "UPDATE filament_spools SET remaining_weight_g = ?2 WHERE id = ?1",
            params![part.spool_id, part.rest],
        )?;
    }
    if let Some(file_id) = d.file_id {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE id = ?1 AND deleted_at IS NULL)",
            params![file_id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(DbError::Other("Modell nicht gefunden".into()));
        }
        let printer_name: String = tx.query_row(
            "SELECT name FROM printers WHERE id = ?1",
            params![job.printer_id],
            |r| r.get(0),
        )?;
        crate::db::insert_print_log_entry(
            &tx,
            &NewPrintLogEntry {
                file_id,
                printed_at: rfc3339_from_unix(job.ended_at),
                note: Some(log_note(
                    &printer_name,
                    g,
                    &job.outcome,
                    partial_percent(job.used_mm, job.slicer_total_mm),
                )),
                photo_png: None,
            },
        )?;
        crate::db::set_print_status(&tx, file_id, "printed")?;
    }
    if mark_job_confirmed(&tx, d.job_id, *first, d.file_id, g, decided_at)? != 1 {
        return Err(DbError::Other("Druck ist nicht mehr offen".into()));
    }
    tx.commit()?;
    Ok(g)
}

pub fn ignore_job(conn: &Connection, job_id: i64, decided_at: &str) -> Result<(), DbError> {
    if mark_job_ignored(conn, job_id, decided_at)? != 1 {
        return Err(DbError::Other("Druck ist nicht mehr offen".into()));
    }
    Ok(())
}

/// Sets or clears why a print ended early (`reason = None` clears reason and note). Works in
/// every state, also for prints the program closed itself. The note is trimmed, an empty one
/// is dropped and a long one is cut at a character boundary.
pub fn set_job_failure(
    conn: &Connection,
    job_id: i64,
    reason: Option<&str>,
    note: Option<&str>,
) -> Result<(), DbError> {
    if let Some(code) = reason {
        if !crate::printer_link::failure::is_failure_reason(code) {
            return Err(DbError::coded(ErrorCode::PrintFailureReasonUnknown));
        }
    }
    let job =
        get_job(conn, job_id)?.ok_or_else(|| DbError::coded(ErrorCode::PrinterJobNotFound))?;
    if job.outcome != "partial" {
        return Err(DbError::coded(ErrorCode::PrinterJobNotPartial));
    }
    let note = reason.and_then(|_| {
        let trimmed = note?.trim();
        (!trimmed.is_empty()).then(|| {
            trimmed
                .chars()
                .take(crate::printer_link::failure::MAX_NOTE_CHARS)
                .collect::<String>()
        })
    });
    conn.execute(
        "UPDATE printer_jobs SET failure_reason = ?2, failure_note = ?3 WHERE id = ?1",
        params![job_id, reason, note],
    )?;
    Ok(())
}

/// Each decision in its own transaction. Returns (confirmed, failed).
pub fn confirm_many(
    conn: &mut Connection,
    decisions: &[Decision],
    decided_at: &str,
) -> (usize, usize) {
    let mut ok = 0;
    let mut failed = 0;
    for d in decisions {
        match confirm_job(conn, d, decided_at) {
            Ok(_) => ok += 1,
            Err(e) => {
                log::error!(target: "drucker", "confirming print {} failed: {e}", d.job_id);
                failed += 1;
            }
        }
    }
    (ok, failed)
}

#[cfg(test)]
mod pure_tests {
    use super::*;

    #[test]
    fn grams_follow_the_slicer_weight_of_the_sv08_prints() {
        assert_eq!(
            grams(303.265800000015, Some(279.17), Some(0.83), 1.75, "PLA"),
            0.9
        );
        assert_eq!(
            grams(18464.74639999127, Some(18440.65), Some(55.0), 1.75, "PLA"),
            55.1
        );
        assert_eq!(
            grams(1331.9600600000035, Some(3440.41), Some(10.26), 1.75, "PLA"),
            4.0
        );
    }

    #[test]
    fn grams_fall_back_to_length_diameter_and_density() {
        // 1000 mm * pi * 0.875^2 = 2405.28 mm^3 = 2.405 cm^3 * 1.24 = 2.98 g
        assert_eq!(grams(1000.0, None, None, 1.75, "PLA"), 3.0);
        assert_eq!(grams(1000.0, Some(0.0), Some(5.0), 1.75, "PLA Matt"), 3.0);
        assert_eq!(grams(1000.0, None, None, 1.75, "PETG-CF"), 3.1);
    }

    #[test]
    fn tiny_or_negative_amounts_become_zero() {
        assert_eq!(grams(0.01, None, None, 1.75, "PLA"), 0.0);
        assert_eq!(grams(-5.0, None, None, 1.75, "PLA"), 0.0);
    }

    #[test]
    fn densities_by_material() {
        assert_eq!(density_g_cm3("PETG"), 1.27);
        assert_eq!(density_g_cm3("abs"), 1.04);
        assert_eq!(density_g_cm3("ASA"), 1.07);
        assert_eq!(density_g_cm3("TPU 95A"), 1.21);
        assert_eq!(density_g_cm3("PA-CF"), 1.14);
        assert_eq!(density_g_cm3("PC"), 1.20);
        assert_eq!(density_g_cm3("Holz"), 1.24);
    }

    #[test]
    fn material_matching_ignores_variants() {
        assert!(materials_match(Some("PLA"), "PLA Matt"));
        assert!(materials_match(Some("petg"), "PETG-CF"));
        assert!(!materials_match(Some("PETG"), "PLA"));
        assert!(materials_match(None, "PLA"));
    }

    #[test]
    fn partial_percent_from_slicer_estimate() {
        assert_eq!(partial_percent(1331.96, Some(3440.41)), Some(39));
        assert_eq!(partial_percent(5000.0, Some(3440.41)), Some(100));
        assert_eq!(partial_percent(10.0, None), None);
    }
}

#[cfg(test)]
mod db_tests {
    use super::*;
    use crate::db::printer_link::{insert_job_if_new, list_open_jobs};
    use crate::printer_link::failure::MAX_NOTE_CHARS;
    use crate::printer_link::{JobOutcome, RemoteJob};

    fn setup() -> Connection {
        let conn = crate::db::connect_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO printers (id, name, position) VALUES (1, 'Sovol SV08', 0);
             INSERT INTO material_units (id, printer_id, name, kind, slot_count, position) VALUES (10, 1, 'Spulenhalter', 'external', 1, 0);
             INSERT INTO filament_spools (id, material, diameter_mm, original_weight_g, remaining_weight_g, created_at, unit_id, slot_index)
                 VALUES (100, 'PLA', 1.75, 1000, 612.4, '2026-09-24', 10, 0);
             INSERT INTO filament_spools (id, material, diameter_mm, original_weight_g, remaining_weight_g, created_at)
                 VALUES (101, 'PETG', 1.75, 1000, 0.5, '2026-09-24');",
        )
        .unwrap();
        let fid =
            crate::db::test_insert_minimal_file(&conn, "Distanzhülse 13,40mm.3mf", None).unwrap();
        conn.execute("UPDATE files SET queue_position = 1 WHERE id = ?1", [fid])
            .unwrap();
        insert_job_if_new(
            &conn,
            1,
            &RemoteJob {
                remote_id: "00003F".into(),
                file_name: "Distanzhulse_13,40mm_PLA_0.2_6m29s.gcode".into(),
                outcome: JobOutcome::Completed,
                raw_status: "completed".into(),
                ended_at: 1789042135.8,
                print_duration_s: 394.65,
                used_mm: 303.2658,
                deductible: true,
                slicer_total_mm: Some(279.17),
                slots: vec![],
                slicer_weight_g: Some(0.83),
                material: Some("PLA".into()),
                thumbnail_path: None,
            },
        )
        .unwrap();
        conn
    }

    fn first_job(conn: &Connection) -> i64 {
        list_open_jobs(conn).unwrap()[0].id
    }

    fn file_id(conn: &Connection) -> i64 {
        conn.query_row("SELECT id FROM files LIMIT 1", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn slots_use_first_large_enough_unit_and_keep_gaps() {
        let conn = setup();
        assert_eq!(suggest_slots(&conn, 1, 2).unwrap(), [Some(100), None]);
        conn.execute_batch(
            "INSERT INTO material_units (id, printer_id, name, kind, slot_count, position)
             VALUES (11, 1, 'AMS', 'bambu_ams', 4, 1), (12, 1, 'AMS 2', 'bambu_ams', 4, 2);
             UPDATE filament_spools SET unit_id = 11, slot_index = 1 WHERE id = 101;
             UPDATE filament_spools SET unit_id = 12, slot_index = 0 WHERE id = 100;",
        )
        .unwrap();
        assert_eq!(suggest_slots(&conn, 1, 2).unwrap(), [None, Some(101)]);
        conn.execute_batch(
            "UPDATE filament_spools SET remaining_weight_g = 0 WHERE id = 101;
             UPDATE filament_spools SET unit_id = 11, slot_index = 2 WHERE id = 100;",
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO filament_spools (id, material, diameter_mm, original_weight_g, remaining_weight_g, created_at, unit_id, slot_index)
             VALUES (102, 'PLA', 1.75, 1000, 100, '2026-09-24', 11, 3);",
        ).unwrap();
        assert_eq!(suggest_slots(&conn, 1, 2).unwrap(), [None, Some(101)]);
    }

    fn two_slots() -> (Connection, Decision) {
        let (conn, mut d) = short_spool();
        conn.execute_batch(
            r#"UPDATE printer_jobs SET used_mm = 50, slicer_total_mm = 100,
                slots_json = '[{"grams":1,"material":"PLA"},{"grams":2,"material":"PETG"}]';
               UPDATE filament_spools SET material = 'PLA', remaining_weight_g = 1 WHERE id = 101;"#,
        ).unwrap();
        d.spool_ids = vec![Some(100), Some(101)];
        (conn, d)
    }

    #[test]
    fn mixed_queue_includes_scaled_slot_totals() {
        let (conn, _) = two_slots();
        conn.execute_batch("INSERT INTO printer_jobs (id,printer_id,remote_id,file_name,outcome,raw_status,ended_at,print_duration_s,used_mm,slicer_total_mm,slicer_weight_g)
            VALUES (99,1,'other','b','completed','completed',1,1,100,100,1);").unwrap();
        let jobs = crate::printer_link::views::list_open_printer_jobs(&conn).unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs.iter().map(|j| j.grams.unwrap()).sum::<f64>(), 2.5);
    }

    #[test]
    fn tiny_positive_slots_round_once_even_on_early_cancellation() {
        for (outcome, used, total, weight) in [
            ("completed", 100.0, None, 0.04),
            ("partial", 0.1, Some(100.0), 40.0),
        ] {
            let (mut conn, d) = short_spool();
            let raw = serde_json::json!([{"grams":weight},{"grams":weight}]).to_string();
            conn.execute(
                "UPDATE printer_jobs SET outcome=?1, used_mm=?2, slicer_total_mm=?3, slots_json=?4",
                (outcome, used, total, raw),
            )
            .unwrap();
            let jobs = crate::printer_link::views::list_open_printer_jobs(&conn).unwrap();
            assert!(jobs[0].slots.is_empty());
            assert_eq!(jobs[0].grams, Some(0.1));
            assert_eq!(confirm_job(&mut conn, &d, "t").unwrap(), 0.1);
            assert_eq!(remaining(&conn, 100), 0.2);
        }
    }

    #[test]
    fn overflowing_weights_only_fall_back_for_the_affected_job() {
        let (conn, _) = two_slots();
        conn.execute_batch(r#"INSERT INTO printer_jobs (id,printer_id,remote_id,file_name,outcome,raw_status,ended_at,print_duration_s,used_mm,slicer_total_mm,slots_json)
            VALUES (99,1,'bad','b','completed','completed',1,1,100,100,'[{"grams":1e308}]'),
                   (98,1,'scaled','c','completed','completed',1,1,100,1e-307,'[{"grams":2}]');"#).unwrap();
        let jobs = crate::printer_link::views::list_open_printer_jobs(&conn).unwrap();
        assert_eq!(jobs.len(), 3);
        assert_eq!(jobs.iter().filter(|j| !j.slots.is_empty()).count(), 1);
    }

    #[test]
    fn oversized_slot_json_is_ignored_even_if_valid() {
        let (conn, d) = two_slots();
        conn.execute(
            "UPDATE printer_jobs SET slots_json=slots_json || ?1",
            [" ".repeat(128 * 1024)],
        )
        .unwrap();
        assert!(get_job(&conn, d.job_id).unwrap().unwrap().slots.is_empty());
    }

    #[test]
    fn zero_slots_cannot_confirm_or_be_the_booked_spool() {
        let (mut conn, mut d) = two_slots();
        conn.execute_batch(r#"UPDATE printer_jobs SET slots_json='[{"grams":0},{"grams":2}]';"#)
            .unwrap();
        d.spool_ids[1] = None;
        assert!(confirm_job(&mut conn, &d, "t").is_err());
        d.spool_ids[1] = Some(101);
        assert_eq!(confirm_job(&mut conn, &d, "t").unwrap(), 1.0);
        assert_eq!(
            conn.query_row("SELECT booked_spool_id FROM printer_jobs", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            101
        );
    }

    #[test]
    fn batch_preview_reserves_replacements_in_confirmation_order() {
        use crate::printer_link::views;
        let (mut conn, d) = two_slots();
        conn.execute_batch("INSERT INTO printer_jobs (id,printer_id,remote_id,file_name,outcome,raw_status,ended_at,print_duration_s,used_mm,slicer_total_mm,slicer_weight_g)
            VALUES (99,1,'other','b','completed','completed',1,1,100,100,1);").unwrap();
        let decisions: Vec<views::JobDecisionDto> = serde_json::from_value(serde_json::json!([
            {"jobId":d.job_id.to_string(),"slotSpoolIds":["100",null]},
            {"jobId":"99","spoolId":"100"}
        ]))
        .unwrap();
        let plans = views::preview_batch(&conn, &decisions).unwrap();
        assert_eq!(plans[0][0].deductions[1].grams, 0.2);
        assert_eq!(plans[1][0].deductions[0].spool_id, "101");
        assert_eq!(plans[1][0].deductions[0].grams, 0.8);
        assert_eq!(plans[1][0].missing_g, 0.2);
        assert_eq!(remaining(&conn, 101), 1.0);
        assert_eq!(
            views::confirm_printer_jobs(&mut conn, decisions, "t")
                .unwrap()
                .confirmed,
            2
        );
        assert_eq!(remaining(&conn, 101), 0.0);
    }

    #[test]
    fn replacement_hex_case_is_ignored_but_pattern_order_matters() {
        let (conn, d) = short_spool();
        conn.execute_batch(r##"UPDATE filament_spools SET material='PLA',color_hex='#00C1AE',color_hexes='["#00C1AE","#ffffff","#000000"]';
            UPDATE filament_spools SET color_hex='#00c1ae',color_hexes='[ "#00c1ae", "#FFFFFF", "#000000" ]' WHERE id=101;"##).unwrap();
        let job = get_job(&conn, d.job_id).unwrap().unwrap();
        let count = || plan_rows(&conn, &job, &d.spool_ids).unwrap()[0].parts.len();
        assert_eq!(count(), 2);
        conn.execute_batch(r##"UPDATE filament_spools SET color_hexes='["#00c1ae","#000000","#ffffff"]' WHERE id=101;"##).unwrap();
        assert_eq!(count(), 1);
    }

    #[test]
    fn slot_transfer_reserves_stock_and_logs_the_sum_once() {
        let (mut conn, d) = two_slots();
        let jobs = crate::printer_link::views::list_open_printer_jobs(&conn).unwrap();
        assert_eq!(jobs[0].slots[1].suggested_spool_id, None);
        let previews = crate::printer_link::views::preview_slots(
            &conn,
            &d.job_id.to_string(),
            &[Some("100".into()), Some("101".into())],
        )
        .unwrap();
        assert_eq!(previews[0].deductions[1].grams, 0.2);
        assert!(!previews[0].material_mismatch);
        assert!(previews[1].material_mismatch);
        assert_eq!(previews[1].missing_g, 0.2);
        let decision = serde_json::from_value(serde_json::json!({
            "jobId": d.job_id.to_string(), "fileId": d.file_id.unwrap().to_string(),
            "slotSpoolIds": ["100", "101"]
        }))
        .unwrap();
        let result =
            crate::printer_link::views::confirm_printer_jobs(&mut conn, vec![decision], "t")
                .unwrap();
        assert_eq!((result.confirmed, result.failed), (1, 0));
        assert_eq!((remaining(&conn, 100), remaining(&conn, 101)), (0.0, 0.0));
        let note: String = conn
            .query_row("SELECT note FROM print_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(note, "Sovol SV08 · 1.5 g");
        assert!(confirm_job(&mut conn, &d, "t").is_err());
    }

    #[test]
    fn slot_failure_rolls_back_all_updates_and_skipped_slots_are_not_charged() {
        let (mut conn, mut d) = two_slots();
        conn.execute_batch(
            "CREATE TRIGGER fail_second BEFORE UPDATE ON filament_spools
            WHEN OLD.id = 101 BEGIN SELECT RAISE(ABORT, 'second spool'); END;",
        )
        .unwrap();
        assert!(confirm_job(&mut conn, &d, "t").is_err());
        assert_eq!((remaining(&conn, 100), remaining(&conn, 101)), (0.3, 1.0));
        assert_eq!(first_job(&conn), d.job_id);
        conn.execute_batch("DROP TRIGGER fail_second").unwrap();
        d.spool_ids = vec![None, None];
        assert!(confirm_job(&mut conn, &d, "t").is_err());
        d.spool_ids[1] = Some(101);
        assert_eq!(confirm_job(&mut conn, &d, "t").unwrap(), 1.0);
        assert_eq!((remaining(&conn, 100), remaining(&conn, 101)), (0.3, 0.0));
    }

    #[test]
    fn the_spool_in_the_printer_is_suggested() {
        let conn = setup();
        assert_eq!(suggest_spool(&conn, 1).unwrap(), Some(100));
        assert_eq!(suggest_spool(&conn, 99).unwrap(), None);
    }

    #[test]
    fn suggestion_skips_empty_slots_unless_all_are_empty() {
        let conn = setup();
        conn.execute_batch(
            "UPDATE filament_spools SET remaining_weight_g = 0 WHERE id = 100;
             INSERT INTO material_units (id, printer_id, name, kind, slot_count, position)
                 VALUES (11, 1, 'AMS', 'bambu_ams', 4, 1);
             UPDATE filament_spools SET unit_id = 11, slot_index = 0 WHERE id = 101;",
        )
        .unwrap();
        assert_eq!(suggest_spool(&conn, 1).unwrap(), Some(101));
        conn.execute("UPDATE filament_spools SET remaining_weight_g = 0", [])
            .unwrap();
        assert_eq!(suggest_spool(&conn, 1).unwrap(), Some(100));
    }

    fn short_spool() -> (Connection, Decision) {
        let conn = setup();
        conn.execute(
            "UPDATE filament_spools SET remaining_weight_g = 0.3 WHERE id = 100",
            [],
        )
        .unwrap();
        let decision = Decision {
            job_id: first_job(&conn),
            spool_ids: vec![Some(100)],
            file_id: Some(file_id(&conn)),
        };
        (conn, decision)
    }

    fn remaining(conn: &Connection, id: i64) -> f64 {
        spool_info(conn, id).unwrap().unwrap().remaining_weight_g
    }

    #[test]
    fn split_uses_storage_and_logs_the_full_weight() {
        let (mut conn, d) = short_spool();
        conn.execute(
            "UPDATE filament_spools SET material = 'PLA', remaining_weight_g = 1 WHERE id = 101",
            [],
        )
        .unwrap();
        let jobs = crate::printer_link::views::list_open_printer_jobs(&conn).unwrap();
        let parts = &jobs[0].deductions;
        assert_eq!(
            parts.iter().map(|p| p.grams).collect::<Vec<_>>(),
            [0.3, 0.6]
        );
        assert_eq!(jobs[0].missing_g, 0.0);
        assert!(confirm_job(
            &mut conn,
            &Decision {
                file_id: Some(999_999),
                ..d.clone()
            },
            "t"
        )
        .is_err());
        assert_eq!((remaining(&conn, 100), remaining(&conn, 101)), (0.3, 1.0));
        assert_eq!(confirm_job(&mut conn, &d, "t").unwrap(), 0.9);
        assert_eq!((remaining(&conn, 100), remaining(&conn, 101)), (0.0, 0.4));
        let note: String = conn
            .query_row("SELECT note FROM print_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(note, "Sovol SV08 · 0.9 g");
    }

    #[test]
    fn split_uses_loaded_spool_before_storage_across_three_spools() {
        let (mut conn, d) = short_spool();
        conn.execute_batch(
            "UPDATE filament_spools SET material = 'PLA' WHERE id = 101;
             INSERT INTO material_units (id, printer_id, name, kind, slot_count, position)
                 VALUES (11, 1, 'AMS', 'bambu_ams', 4, 1);
             INSERT INTO filament_spools (id, material, diameter_mm, original_weight_g, remaining_weight_g, created_at, unit_id, slot_index)
                 VALUES (102, 'PLA', 1.75, 1000, 0.4, '2026-09-24', 11, 0);",
        ).unwrap();
        confirm_job(&mut conn, &d, "t").unwrap();
        assert_eq!(
            [100, 102, 101].map(|id| remaining(&conn, id)),
            [0.0, 0.0, 0.3]
        );
    }

    #[test]
    fn shortage_is_previewed_and_confirmation_still_records_total() {
        let (mut conn, d) = short_spool();
        let preview =
            crate::printer_link::views::preview_printer_job(&conn, &d.job_id.to_string(), "100")
                .unwrap();
        assert_eq!(preview.missing_g, 0.6);
        confirm_job(&mut conn, &d, "t").unwrap();
        assert_eq!(remaining(&conn, 100), 0.0);
        assert_eq!(remaining(&conn, 101), 0.5);
        let booked: f64 = conn
            .query_row("SELECT booked_g FROM printer_jobs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(booked, 0.9);
    }

    #[test]
    fn differences_in_brand_material_diameter_or_color_exclude_a_spool() {
        let (mut conn, d) = short_spool();
        conn.execute_batch(
            "INSERT INTO filament_spools (id, manufacturer, material, diameter_mm, color, color_hex, original_weight_g, remaining_weight_g, created_at)
             VALUES (102, 'Other', 'PLA', 1.75, NULL, NULL, 1000, 1, '2026-09-24'),
                    (103, NULL, 'PLA Matt', 1.75, NULL, NULL, 1000, 1, '2026-09-24'),
                    (104, NULL, 'PLA', 2.85, NULL, NULL, 1000, 1, '2026-09-24'),
                    (105, NULL, 'PLA', 1.75, 'Blue', NULL, 1000, 1, '2026-09-24'),
                    (106, NULL, 'PLA', 1.75, NULL, '#112233', 1000, 1, '2026-09-24');",
        ).unwrap();
        confirm_job(&mut conn, &d, "t").unwrap();
        for id in 102..=106 {
            assert_eq!(remaining(&conn, id), 1.0);
        }
    }

    #[test]
    fn confirming_books_grams_log_and_printed_status() {
        let mut conn = setup();
        let job = first_job(&conn);
        let fid = file_id(&conn);
        let g = confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(100)],
                file_id: Some(fid),
            },
            "2026-09-24T20:00:00Z",
        )
        .unwrap();
        assert_eq!(g, 0.9);
        let rest: f64 = conn
            .query_row(
                "SELECT remaining_weight_g FROM filament_spools WHERE id = 100",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rest, 611.5);
        let (status, queue): (String, Option<i64>) = conn
            .query_row(
                "SELECT print_status, queue_position FROM files WHERE id = ?1",
                [fid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "printed");
        assert_eq!(queue, None);
        let note: String = conn
            .query_row(
                "SELECT note FROM print_log WHERE file_id = ?1",
                [fid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(note, "Sovol SV08 · 0.9 g");
        assert!(list_open_jobs(&conn).unwrap().is_empty());
    }

    #[test]
    fn confirming_without_model_only_books_grams() {
        let mut conn = setup();
        let job = first_job(&conn);
        confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(100)],
                file_id: None,
            },
            "t",
        )
        .unwrap();
        let logs: i64 = conn
            .query_row("SELECT COUNT(*) FROM print_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(logs, 0);
    }

    #[test]
    fn remaining_weight_never_goes_below_zero() {
        let mut conn = setup();
        let job = first_job(&conn);
        confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(101)],
                file_id: None,
            },
            "t",
        )
        .unwrap();
        let rest: f64 = conn
            .query_row(
                "SELECT remaining_weight_g FROM filament_spools WHERE id = 101",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rest, 0.0);
    }

    #[test]
    fn a_failing_step_rolls_everything_back() {
        let mut conn = setup();
        let job = first_job(&conn);
        let err = confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(100)],
                file_id: Some(999_999),
            },
            "t",
        );
        assert!(err.is_err());
        let rest: f64 = conn
            .query_row(
                "SELECT remaining_weight_g FROM filament_spools WHERE id = 100",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rest, 612.4);
        assert_eq!(list_open_jobs(&conn).unwrap().len(), 1);
    }

    #[test]
    fn missing_spool_is_an_error() {
        let mut conn = setup();
        let job = first_job(&conn);
        assert!(confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(555)],
                file_id: None
            },
            "t"
        )
        .is_err());
    }

    #[test]
    fn a_resin_bottle_is_never_booked_and_nothing_changes() {
        let mut conn = setup();
        conn.execute(
            "INSERT INTO filament_spools (id, kind, material, diameter_mm, original_weight_g, remaining_weight_g, created_at)
             VALUES (200, 'resin', 'Standard', 1.75, 1000, 640.5, '2026-09-25')",
            [],
        )
        .unwrap();
        let job = first_job(&conn);
        let err = confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(200)],
                file_id: None,
            },
            "t",
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("Resin"),
            "unerwartete Meldung: {err}"
        );
        let rest: f64 = conn
            .query_row(
                "SELECT remaining_weight_g FROM filament_spools WHERE id = 200",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rest, 640.5);
        assert_eq!(
            list_open_jobs(&conn).unwrap().len(),
            1,
            "der Druck bleibt offen"
        );
        assert_eq!(spool_info(&conn, 200).unwrap(), None);
    }

    #[test]
    fn resin_is_never_suggested_even_if_it_sat_in_a_slot() {
        // The app never puts a resin bottle into a slot; a crafted DB could still
        // contain one. The suggestion skips it and takes the next filament spool.
        let conn = setup();
        conn.execute_batch(
            "INSERT INTO material_units (id, printer_id, name, kind, slot_count, position) VALUES (5, 1, 'AMS', 'bambu_ams', 4, 0);
             INSERT INTO filament_spools (id, kind, material, diameter_mm, original_weight_g, remaining_weight_g, created_at, unit_id, slot_index)
                 VALUES (200, 'resin', 'Standard', 1.75, 1000, 640.5, '2026-09-25', 5, 0);",
        )
        .unwrap();
        assert_eq!(suggest_spool(&conn, 1).unwrap(), Some(100));
    }

    #[test]
    fn a_job_can_be_decided_only_once() {
        let mut conn = setup();
        let job = first_job(&conn);
        ignore_job(&conn, job, "t").unwrap();
        assert!(ignore_job(&conn, job, "t").is_err());
        assert!(confirm_job(
            &mut conn,
            &Decision {
                job_id: job,
                spool_ids: vec![Some(100)],
                file_id: None
            },
            "t"
        )
        .is_err());
    }

    /// A print that ended early, in the given way: offered (with usage) or closed by the program (without).
    fn ended_early(conn: &Connection, remote_id: &str, deductible: bool) -> i64 {
        insert_job_if_new(
            conn,
            1,
            &RemoteJob {
                remote_id: remote_id.into(),
                file_name: "Halter.gcode".into(),
                outcome: JobOutcome::Partial,
                raw_status: "cancelled".into(),
                ended_at: 1789042200.0,
                print_duration_s: 120.0,
                used_mm: if deductible { 150.0 } else { 0.0 },
                deductible,
                slicer_total_mm: None,
                slots: vec![],
                slicer_weight_g: None,
                material: None,
                thumbnail_path: None,
            },
        )
        .unwrap();
        conn.query_row(
            "SELECT id FROM printer_jobs WHERE remote_id = ?1",
            [remote_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn failure_of(conn: &Connection, job: i64) -> (Option<String>, Option<String>) {
        let j = get_job(conn, job).unwrap().unwrap();
        (j.failure_reason, j.failure_note)
    }

    fn code_of(error: DbError, code: ErrorCode) -> bool {
        matches!(error, DbError::Coded { code: found, .. } if found == code)
    }

    #[test]
    fn a_reason_is_set_changed_and_cleared_in_every_state() {
        let mut conn = setup();
        let open = ended_early(&conn, "A@1", true);
        let closed = ended_early(&conn, "B@2", false);
        let confirmed = ended_early(&conn, "C@3", true);
        confirm_job(
            &mut conn,
            &Decision {
                job_id: confirmed,
                spool_ids: vec![Some(100)],
                file_id: None,
            },
            "t",
        )
        .unwrap();
        let ignored = ended_early(&conn, "D@4", true);
        ignore_job(&conn, ignored, "t").unwrap();
        for job in [open, closed, confirmed, ignored] {
            set_job_failure(&conn, job, Some("clog"), None).unwrap();
            assert_eq!(
                failure_of(&conn, job),
                (Some("clog".into()), None),
                "job {job}"
            );
            set_job_failure(&conn, job, Some("other"), Some("  Kabel  ")).unwrap();
            assert_eq!(
                failure_of(&conn, job),
                (Some("other".into()), Some("Kabel".into()))
            );
            set_job_failure(&conn, job, None, Some("left over")).unwrap();
            assert_eq!(
                failure_of(&conn, job),
                (None, None),
                "null clears both fields"
            );
        }
        // Setting a reason decides nothing: state, booking and the auto flag stay.
        let stored = get_job(&conn, closed).unwrap().unwrap();
        assert_eq!(
            (stored.state.as_str(), stored.auto_closed),
            ("ignored", true)
        );
    }

    #[test]
    fn a_long_note_is_cut_at_a_character_and_an_empty_one_is_dropped() {
        let conn = setup();
        let job = ended_early(&conn, "A@1", true);
        let long = "ä".repeat(MAX_NOTE_CHARS + 25);
        set_job_failure(&conn, job, Some("other"), Some(&long)).unwrap();
        assert_eq!(failure_of(&conn, job).1, Some("ä".repeat(MAX_NOTE_CHARS)));
        set_job_failure(&conn, job, Some("other"), Some("   ")).unwrap();
        assert_eq!(failure_of(&conn, job).1, None);
    }

    #[test]
    fn only_a_listed_reason_on_a_print_that_ended_early_is_accepted() {
        let conn = setup();
        let early = ended_early(&conn, "A@1", true);
        let finished = first_job(&conn);
        set_job_failure(&conn, early, Some("clog"), None).unwrap();
        assert!(code_of(
            set_job_failure(&conn, early, Some("Clog"), None).unwrap_err(),
            ErrorCode::PrintFailureReasonUnknown
        ));
        assert!(code_of(
            set_job_failure(&conn, early, Some(""), None).unwrap_err(),
            ErrorCode::PrintFailureReasonUnknown
        ));
        assert_eq!(
            failure_of(&conn, early).0.as_deref(),
            Some("clog"),
            "a refused change leaves the old reason"
        );
        assert!(code_of(
            set_job_failure(&conn, finished, Some("clog"), None).unwrap_err(),
            ErrorCode::PrinterJobNotPartial
        ));
        assert!(code_of(
            set_job_failure(&conn, finished, None, None).unwrap_err(),
            ErrorCode::PrinterJobNotPartial
        ));
        assert!(code_of(
            set_job_failure(&conn, 424242, Some("clog"), None).unwrap_err(),
            ErrorCode::PrinterJobNotFound
        ));
    }

    #[test]
    fn confirm_many_counts_successes_and_failures() {
        let mut conn = setup();
        let job = first_job(&conn);
        let (ok, failed) = confirm_many(
            &mut conn,
            &[
                Decision {
                    job_id: job,
                    spool_ids: vec![Some(100)],
                    file_id: None,
                },
                Decision {
                    job_id: 424242,
                    spool_ids: vec![Some(100)],
                    file_id: None,
                },
            ],
            "t",
        );
        assert_eq!((ok, failed), (1, 1));
    }

    #[test]
    fn notes_are_language_neutral() {
        assert_eq!(log_note("SV08", 0.9, "completed", None), "SV08 · 0.9 g");
        assert_eq!(
            log_note("SV08", 4.0, "partial", Some(39)),
            "SV08 · 4.0 g · 39 %"
        );
        assert_eq!(log_note("SV08", 4.0, "partial", None), "SV08 · 4.0 g · ✕");
    }
}
