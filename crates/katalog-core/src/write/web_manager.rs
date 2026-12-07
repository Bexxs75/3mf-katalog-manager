//! Strict web admission around the same transaction-free database operations
//! used by the desktop adapters. No nested transactions or stringified SQL errors.
use super::{
    manager as m, printers as desktop,
    web::{exists, invalid, invalid_with, outcome, transaction, Outcome},
    WriteError, WriteResult,
};
use crate::{db, error_code::ErrorCode, read::manager as read};
use db::printers as p;
use rusqlite::Connection;

pub const MAX_SPOOLS: i64 = 5000;
pub const MAX_PRINTERS: i64 = 200;
pub const MAX_UNITS: i64 = 50;
/// All spool images together (each one is at most `MAX_CUSTOM_IMAGE_BYTES`). The web refuses a
/// further image rather than letting the catalog grow without bound.
pub const MAX_SPOOL_IMAGE_TOTAL_BYTES: i64 = 200 * 1024 * 1024;
/// Multiplication by ten in round_tenth must remain representable.
pub const MAX_WEIGHT: f64 = f64::MAX / 10.0;

// In these DB-only manager helpers Other denotes a business rejection. SQL
// errors retain their typed Busy/Locked classification through WriteError.
fn business(e: db::error::DbError) -> WriteError {
    match e {
        // The German text of such a rejection is not for the interface: the web
        // answers with the generic refusal (the browser never offers these cases).
        db::error::DbError::Other(_) => WriteError::coded(ErrorCode::ReqInvalidArguments),
        e => e.into(),
    }
}
fn text(value: &str) -> WriteResult<()> {
    if value.encode_utf16().count() > 120 {
        return Err(invalid_with(ErrorCode::TextTooLong, [120]));
    }
    Ok(())
}
fn optional_text(value: &Option<String>) -> WriteResult<()> {
    if let Some(s) = value {
        text(s)?;
    }
    Ok(())
}
fn quota(c: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql], max: i64) -> WriteResult<()> {
    let n: i64 = c.query_row(sql, args, |r| r.get(0))?;
    if n >= max {
        return Err(invalid_with(ErrorCode::WebLimitReached, [max]));
    }
    Ok(())
}
/// Refuses when the stored spool images, without those of `except` (the spool being replaced),
/// plus `added` bytes would pass the total. Values are in whole megabytes for the text.
fn image_room(c: &Connection, except: Option<i64>, added: i64) -> WriteResult<()> {
    let used: i64 = c.query_row(
        "SELECT COALESCE(SUM(length(image_png)),0) FROM filament_spools WHERE id IS NOT ?1",
        [except],
        |r| r.get(0),
    )?;
    if used.saturating_add(added) > MAX_SPOOL_IMAGE_TOTAL_BYTES {
        return Err(invalid_with(
            ErrorCode::WebImageQuotaReached,
            [MAX_SPOOL_IMAGE_TOTAL_BYTES / (1024 * 1024)],
        ));
    }
    Ok(())
}
fn image_len(record: &db::models::NewFilamentSpool) -> i64 {
    record.image_png.as_ref().map_or(0, |b| b.len() as i64)
}
fn prepare(s: &read::FilamentSpoolDto) -> WriteResult<db::models::NewFilamentSpool> {
    if !db::models::SPOOL_KINDS.contains(&s.kind.as_str()) {
        return Err(invalid(ErrorCode::InvalidMaterialKind));
    }
    if s.material.trim().is_empty() {
        return Err(invalid(ErrorCode::MaterialEmpty));
    }
    text(&s.material)?;
    for v in [&s.manufacturer, &s.color, &s.location] {
        optional_text(v)?;
    }
    if s.color_hex
        .as_ref()
        .is_some_and(|s| !p::is_valid_color_hex(s))
    {
        return Err(invalid(ErrorCode::InvalidColor));
    }
    m::validate_color_hexes(&s.color_hexes)?;
    if !s.diameter_mm.is_finite()
        || (s.kind == "filament" && !(s.diameter_mm > 0.0 && s.diameter_mm <= 5.0))
    {
        return Err(invalid(ErrorCode::InvalidDiameter));
    }
    if !s.original_weight_g.is_finite()
        || s.original_weight_g <= 0.0
        || s.original_weight_g > MAX_WEIGHT
        || p::round_tenth(s.original_weight_g) <= 0.0
        || !s.remaining_weight_g.is_finite()
        || s.remaining_weight_g < 0.0
        || s.remaining_weight_g > s.original_weight_g
    {
        return Err(invalid(ErrorCode::InvalidAmount));
    }
    if s.price.is_some_and(|p| !p.is_finite() || p < 0.0) {
        return Err(invalid(ErrorCode::InvalidPrice));
    }
    m::filament_dto_to_record(s)
}
pub fn add_filament_spool(
    c: &mut Connection,
    s: read::FilamentSpoolDto,
) -> WriteResult<Outcome<read::FilamentSpoolDto>> {
    let record = prepare(&s)?;
    transaction(c, |c| {
        quota(c, "SELECT count(*) FROM filament_spools", &[], MAX_SPOOLS)?;
        image_room(c, None, image_len(&record))?;
        let id = db::insert_filament_spool(c, &record)?;
        let changes = c.changes();
        Ok(outcome(
            read::spool_record_to_dto(db::get_filament_spool(c, id)?),
            changes,
        ))
    })
}
pub fn update_filament_spool(
    c: &mut Connection,
    id: i64,
    s: read::FilamentSpoolDto,
    replace_image: bool,
) -> WriteResult<Outcome<read::FilamentSpoolDto>> {
    let record = prepare(&s)?;
    transaction(c, |c| {
        exists(c, "filament_spools", id)?;
        if replace_image {
            image_room(c, Some(id), image_len(&record))?;
        }
        db::update_filament_spool_image_policy(c, id, &record, replace_image).map_err(business)?;
        let changes = c.changes();
        Ok(outcome(
            read::spool_record_to_dto(db::get_filament_spool(c, id)?),
            changes,
        ))
    })
}
pub fn delete_filament_spool(c: &mut Connection, id: i64) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "filament_spools", id)?;
        db::delete_filament_spool(c, id)?;
        Ok(outcome((), c.changes()))
    })
}
/// Web "Restock": same row creation as the desktop, but bounded by the web spool
/// quota and strict value limits. Every call creates `count` more rows, so a
/// repeated request creates them again (not idempotent).
pub fn restock_filament_spool(
    c: &mut Connection,
    template_id: i64,
    count: i64,
    weight: f64,
    price: Option<f64>,
    location: Option<String>,
) -> WriteResult<Outcome<Vec<read::FilamentSpoolDto>>> {
    if !(1..=m::RESTOCK_MAX_COUNT).contains(&count) {
        return Err(invalid(ErrorCode::InvalidCount));
    }
    if !weight.is_finite()
        || weight > MAX_WEIGHT
        || p::round_tenth(weight) <= 0.0
        || price.is_some_and(|v| !v.is_finite() || !(0.0..=MAX_WEIGHT).contains(&v))
    {
        return Err(invalid(ErrorCode::InvalidAmount));
    }
    optional_text(&location)?;
    transaction(c, |c| {
        exists(c, "filament_spools", template_id)?;
        let n: i64 = c.query_row("SELECT count(*) FROM filament_spools", [], |r| r.get(0))?;
        if n + count > MAX_SPOOLS {
            return Err(invalid_with(ErrorCode::WebLimitReached, [MAX_SPOOLS]));
        }
        // Every new row carries the template's image along.
        let image: i64 = c.query_row(
            "SELECT COALESCE(length(image_png),0) FROM filament_spools WHERE id=?1",
            [template_id],
            |r| r.get(0),
        )?;
        image_room(c, None, image.saturating_mul(count))?;
        let created = m::restock_in(c, template_id, count, weight, price, location)?;
        // c.changes() would only report the last insert; the audit counts all rows.
        let rows = created.len() as u64;
        Ok(outcome(created, rows))
    })
}
/// Web "Use": subtracts from the current remainder (clamped at 0), so repeating a
/// request subtracts again (not idempotent).
pub fn consume_resin(
    c: &mut Connection,
    id: i64,
    amount_ml: f64,
) -> WriteResult<Outcome<read::FilamentSpoolDto>> {
    if !amount_ml.is_finite() || amount_ml > MAX_WEIGHT || p::round_tenth(amount_ml) <= 0.0 {
        return Err(invalid(ErrorCode::InvalidAmount));
    }
    transaction(c, |c| {
        exists(c, "filament_spools", id)?;
        let kind: String =
            c.query_row("SELECT kind FROM filament_spools WHERE id=?1", [id], |r| {
                r.get(0)
            })?;
        if kind != db::models::SPOOL_KIND_RESIN {
            return Err(invalid(ErrorCode::ConsumeOnlyResin));
        }
        let updated = m::consume_resin_in(c, id, p::round_tenth(amount_ml))?;
        Ok(outcome(updated, c.changes()))
    })
}
pub fn add_printer(
    c: &mut Connection,
    name: &str,
    holder: &str,
    kind: &str,
) -> WriteResult<Outcome<read::PrinterDto>> {
    add_printer_with_setup(c, name, holder, kind, None, &[])
}
/// Printer with its details and further units in one transaction; a refused part creates nothing.
pub fn add_printer_with_setup(
    c: &mut Connection,
    name: &str,
    holder: &str,
    kind: &str,
    details: Option<desktop::PrinterDetails>,
    units: &[desktop::NewUnit],
) -> WriteResult<Outcome<read::PrinterDto>> {
    if let Some(details) = &details {
        desktop::validate_printer_details(details)?;
    }
    transaction(c, |c| {
        quota(c, "SELECT count(*) FROM printers", &[], MAX_PRINTERS)?;
        let id = p::insert_printer_of_kind(c, name, kind).map_err(business)?;
        let changes = c.changes();
        quota(
            c,
            "SELECT count(*) FROM material_units WHERE printer_id=?1",
            &[&id],
            MAX_UNITS,
        )?;
        if kind == p::PRINTER_KIND_RESIN {
            p::insert_resin_vat(c, id, holder).map_err(business)?;
        } else {
            p::insert_unit(c, id, "external", holder, None).map_err(business)?;
        }
        if let Some(details) = details {
            desktop::update_details(c, id, details).map_err(business)?;
        }
        for unit in units {
            quota(
                c,
                "SELECT count(*) FROM material_units WHERE printer_id=?1",
                &[&id],
                MAX_UNITS,
            )?;
            p::insert_unit(c, id, &unit.kind, &unit.name, unit.slot_count).map_err(business)?;
        }
        let printer = read::list_printers_with_conn(c)
            .map_err(read_error)?
            .into_iter()
            .find(|p| p.id == id.to_string())
            .expect("inserted printer");
        Ok(outcome(printer, changes))
    })
}
/// Sets or removes (`None`) the photo of a printer. The caller has already decoded and size-checked
/// the Base64 text; format and size are checked again here.
pub fn set_printer_image(
    c: &mut Connection,
    id: i64,
    image: Option<&[u8]>,
) -> WriteResult<Outcome<()>> {
    if let Some(bytes) = image {
        desktop::validate_printer_image(bytes)?;
    }
    transaction(c, |c| {
        exists(c, "printers", id)?;
        p::set_printer_image(c, id, image).map_err(business)?;
        Ok(outcome((), c.changes()))
    })
}
fn read_error(e: crate::read::ReadError) -> WriteError {
    if e.busy {
        WriteError::Busy { message: e.message }
    } else {
        WriteError::from(e.message)
    }
}
pub fn rename_printer(c: &mut Connection, id: i64, name: &str) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "printers", id)?;
        p::rename_printer(c, id, name).map_err(business)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn update_printer_details(
    c: &mut Connection,
    id: i64,
    details: desktop::PrinterDetails,
) -> WriteResult<Outcome<()>> {
    desktop::validate_printer_details(&details)?;
    transaction(c, |c| {
        exists(c, "printers", id)?;
        desktop::update_details(c, id, details).map_err(business)?;
        // Count the updated printer, not the final keep-out INSERT/DELETE.
        Ok(outcome((), 1))
    })
}
pub fn reorder_printers(c: &mut Connection, ids: &[i64]) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        p::reorder_printers(c, ids).map_err(business)?;
        Ok(outcome((), ids.len() as u64))
    })
}
pub fn delete_printer(c: &mut Connection, id: i64) -> WriteResult<Outcome<usize>> {
    transaction(c, |c| {
        exists(c, "printers", id)?;
        let n = p::delete_printer(c, id).map_err(business)?;
        Ok(outcome(n, c.changes()))
    })
}
pub fn add_unit(
    c: &mut Connection,
    printer: i64,
    kind: &str,
    name: &str,
    slots: Option<i64>,
) -> WriteResult<Outcome<read::MaterialUnitDto>> {
    transaction(c, |c| {
        exists(c, "printers", printer)?;
        quota(
            c,
            "SELECT count(*) FROM material_units WHERE printer_id=?1",
            &[&printer],
            MAX_UNITS,
        )?;
        let id = p::insert_unit(c, printer, kind, name, slots).map_err(business)?;
        let changes = c.changes();
        let unit = p::list_units(c)?
            .into_iter()
            .find(|u| u.id == id)
            .expect("inserted unit");
        Ok(outcome(read::unit_dto(unit), changes))
    })
}
pub fn update_unit(
    c: &mut Connection,
    id: i64,
    name: &str,
    slots: Option<i64>,
    kind: Option<&str>,
) -> WriteResult<Outcome<usize>> {
    transaction(c, |c| {
        exists(c, "material_units", id)?;
        let n = p::update_unit(c, id, name, slots, kind).map_err(business)?;
        Ok(outcome(n, c.changes()))
    })
}
pub fn delete_unit(c: &mut Connection, id: i64) -> WriteResult<Outcome<usize>> {
    transaction(c, |c| {
        exists(c, "material_units", id)?;
        let n = p::delete_unit(c, id).map_err(business)?;
        Ok(outcome(n, c.changes()))
    })
}
pub fn reorder_units(c: &mut Connection, printer: i64, ids: &[i64]) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "printers", printer)?;
        p::reorder_units(c, printer, ids).map_err(business)?;
        Ok(outcome((), ids.len() as u64))
    })
}
pub fn load_spool(
    c: &mut Connection,
    spool: i64,
    unit: i64,
    slot: i64,
) -> WriteResult<Outcome<desktop::LoadResultDto>> {
    transaction(c, |c| {
        exists(c, "filament_spools", spool)?;
        exists(c, "material_units", unit)?;
        // Prevent overflow in the desktop helper's human-readable slot number.
        if !(0..16).contains(&slot) {
            return Err(invalid(ErrorCode::InvalidSlot));
        }
        let same: bool = c.query_row(
            "SELECT unit_id IS ?1 AND slot_index IS ?2 FROM filament_spools WHERE id=?3",
            rusqlite::params![unit, slot, spool],
            |r| r.get(0),
        )?;
        let loaded = p::load_spool(c, spool, unit, slot).map_err(business)?;
        let changes = if same { 0 } else { c.changes() };
        Ok(outcome(
            desktop::LoadResultDto {
                displaced_spool_id: loaded.displaced_spool_id.map(|id| id.to_string()),
            },
            changes,
        ))
    })
}
pub fn unload_spool(
    c: &mut Connection,
    spool: i64,
    location: Option<String>,
) -> WriteResult<Outcome<Option<String>>> {
    optional_text(&location)?;
    transaction(c, |c| {
        exists(c, "filament_spools", spool)?;
        let location = p::unload_spool(c, spool, location.as_deref()).map_err(business)?;
        Ok(outcome(location, c.changes()))
    })
}
