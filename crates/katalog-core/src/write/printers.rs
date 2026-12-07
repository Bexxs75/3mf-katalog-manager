use super::{WriteError, WriteResult};
use crate::db;
use crate::db::printers as p;
use crate::error_code::ErrorCode;
use crate::read::manager::{list_printers_with_conn, unit_dto, MaterialUnitDto, PrinterDto};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterDetails {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub nozzle_mm: Option<f64>,
    #[serde(default = "default_nozzle_material")]
    pub nozzle_material: String,
    pub bed_x_mm: Option<f64>,
    pub bed_y_mm: Option<f64>,
    pub bed_z_mm: Option<f64>,
    #[serde(default = "default_bed_shape")]
    pub bed_shape: String,
    #[serde(default)]
    pub keep_outs: Vec<KeepOutInput>,
}
/// Allowed values of `printers.nozzle_material`; `unknown` never triggers the abrasive-filament hint.
pub const NOZZLE_MATERIALS: &[&str] = &["unknown", "brass", "hardened_steel", "tungsten_carbide", "ruby"];
fn default_nozzle_material() -> String {
    "unknown".into()
}
fn default_bed_shape() -> String {
    "rect".into()
}
impl Default for PrinterDetails {
    fn default() -> Self {
        Self {
            manufacturer: None,
            model: None,
            nozzle_mm: None,
            nozzle_material: default_nozzle_material(),
            bed_x_mm: None,
            bed_y_mm: None,
            bed_z_mm: None,
            bed_shape: default_bed_shape(),
            keep_outs: Vec::new(),
        }
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepOutInput {
    pub name: Option<String>,
    pub outline: Vec<[f64; 2]>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadResultDto {
    pub displaced_spool_id: Option<String>,
}
#[track_caller]
pub fn in_tx<T>(
    conn: &mut Connection,
    f: impl FnOnce(&Connection) -> Result<T, db::error::DbError>,
) -> WriteResult<T> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // No `.map_err(|e| e.to_string())` here: going through `From<DbError>` directly
    // keeps `DbError::Invalid` (e.g. a rejected printer/unit name) marked `expected`.
    let value = f(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(value)
}
pub fn parse_id(value: &str, what: &str) -> WriteResult<i64> {
    value
        .parse()
        .map_err(|_| format!("ungueltige {what}-ID").into())
}
/// A unit created together with its printer (e.g. the AMS a template suggests).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewUnit {
    pub kind: String,
    pub name: String,
    pub slot_count: Option<i64>,
}

/// Largest stored printer photo. The app shrinks a chosen photo to about 640 px first, so this
/// only guards against a caller that skips that step.
pub const MAX_PRINTER_IMAGE_BYTES: usize = 1024 * 1024;

pub fn add_printer_with_conn(
    conn: &mut Connection,
    name: &str,
    holder_name: &str,
    kind: &str,
) -> WriteResult<PrinterDto> {
    add_printer_with_setup(conn, name, holder_name, kind, None, &[])
}

/// Printer, spool holder (or resin vat), optional details and further units in ONE transaction:
/// if any part is refused, nothing is created.
pub fn add_printer_with_setup(
    conn: &mut Connection,
    name: &str,
    holder_name: &str,
    kind: &str,
    details: Option<PrinterDetails>,
    units: &[NewUnit],
) -> WriteResult<PrinterDto> {
    if let Some(details) = &details {
        validate_printer_details(details)?;
    }
    // Every filament printer gets a spool holder (1 slot) right away, so printers
    // without an AMS can take a spool immediately; a resin printer gets its only
    // unit, the resin vat, instead. Both in one transaction: if the unit fails, no
    // printer is created either.
    let id = in_tx(conn, |tx| {
        let id = p::insert_printer_of_kind(tx, name, kind)?;
        if kind == p::PRINTER_KIND_RESIN {
            p::insert_resin_vat(tx, id, holder_name)?;
        } else {
            p::insert_unit(tx, id, "external", holder_name, None)?;
        }
        if let Some(details) = details {
            update_details(tx, id, details)?;
        }
        for unit in units {
            p::insert_unit(tx, id, &unit.kind, &unit.name, unit.slot_count)?;
        }
        Ok(id)
    })?;
    list_printers_with_conn(conn)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|printer| printer.id == id.to_string())
        .ok_or_else(|| "Drucker nach dem Anlegen nicht gefunden".to_string().into())
}
/// Size and type of a printer photo (PNG, JPEG or WebP).
pub fn validate_printer_image(bytes: &[u8]) -> WriteResult<()> {
    if bytes.len() > MAX_PRINTER_IMAGE_BYTES {
        return Err(WriteError::expected("imageUploadTooLarge"));
    }
    super::validate_image_format(bytes)
}
/// Decodes the Base64 text of a printer photo. The length is checked first so an oversized text
/// never allocates its decoded copy.
pub fn decode_printer_image(base64_text: &str) -> WriteResult<Vec<u8>> {
    use base64::Engine;
    if base64_text.len() > MAX_PRINTER_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(WriteError::expected("imageUploadTooLarge"));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64_text)
        .map_err(|_| WriteError::expected("imageUploadUnreadable"))?;
    validate_printer_image(&bytes)?;
    Ok(bytes)
}
/// Sets (`Some`) or removes (`None`) the photo of a printer; removing is a single step.
pub fn set_printer_image_with_conn(
    conn: &mut Connection,
    id: i64,
    image: Option<&[u8]>,
) -> WriteResult<()> {
    if let Some(bytes) = image {
        validate_printer_image(bytes)?;
    }
    in_tx(conn, |tx| p::set_printer_image(tx, id, image))
}
pub fn validate_printer_details(details: &PrinterDetails) -> WriteResult<()> {
    for (value, code) in [
        (&details.manufacturer, ErrorCode::PrinterManufacturerTooLong),
        (&details.model, ErrorCode::PrinterModelTooLong),
    ] {
        if let Some(value) = value {
            db::error::validate_text_length(value, 120, code)?;
        }
    }
    // The axis letter is data, not wording; the nozzle has a code of its own.
    for (value, min, max, axis) in [
        (details.nozzle_mm, 0.1, 2.0, None),
        (details.bed_x_mm, 1.0, 2000.0, Some("X")),
        (details.bed_y_mm, 1.0, 2000.0, Some("Y")),
        (details.bed_z_mm, 1.0, 2000.0, Some("Z")),
    ] {
        if value.is_some_and(|v| !v.is_finite() || v < min || v > max) {
            return Err(match axis {
                None => WriteError::coded_with(ErrorCode::PrinterNozzleOutOfRange, [min, max]),
                Some(axis) => WriteError::coded_with(
                    ErrorCode::PrinterBedOutOfRange,
                    [axis.to_string(), min.to_string(), max.to_string()],
                ),
            });
        }
    }
    if !NOZZLE_MATERIALS.contains(&details.nozzle_material.as_str()) {
        return Err(WriteError::coded(ErrorCode::PrinterNozzleMaterialInvalid));
    }
    validate_bed_geometry(details)?;
    Ok(())
}
pub fn update_details(
    tx: &Connection,
    id: i64,
    details: PrinterDetails,
) -> Result<(), db::error::DbError> {
    let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let changed = tx.execute(
            "UPDATE printers SET manufacturer=?1, model=?2, nozzle_mm=?3, bed_x_mm=?4, bed_y_mm=?5, bed_z_mm=?6, bed_shape=?8, nozzle_material=?9 WHERE id=?7",
            rusqlite::params![clean(details.manufacturer), clean(details.model), details.nozzle_mm, details.bed_x_mm, details.bed_y_mm, details.bed_z_mm, id, details.bed_shape, details.nozzle_material],
        )?;
    if changed == 0 {
        return Err(db::error::DbError::coded(ErrorCode::PrinterNotFound));
    }
    tx.execute("DELETE FROM printer_keep_outs WHERE printer_id=?1", [id])?;
    for (position, zone) in details.keep_outs.iter().enumerate() {
        let json = serde_json::to_string(&zone.outline)
            .map_err(|e| db::error::DbError::Other(e.to_string()))?;
        tx.execute("INSERT INTO printer_keep_outs (printer_id, position, name, outline_json) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![id, position as i64, zone.name, json])?;
    }
    Ok(())
}
pub fn update_printer_details_with_conn(
    conn: &mut Connection,
    id: i64,
    details: PrinterDetails,
) -> WriteResult<()> {
    validate_printer_details(&details)?;
    in_tx(conn, |tx| update_details(tx, id, details))
}
pub fn load_spool_with_conn(
    conn: &mut Connection,
    spool_id: &str,
    unit_id: &str,
    slot_index: i64,
) -> WriteResult<LoadResultDto> {
    let spool = parse_id(spool_id, "Spulen")?;
    let unit = parse_id(unit_id, "Einheit")?;
    let outcome = in_tx(conn, |tx| p::load_spool(tx, spool, unit, slot_index))?;
    Ok(LoadResultDto {
        displaced_spool_id: outcome.displaced_spool_id.map(|id| id.to_string()),
    })
}
pub fn unload_spool_with_conn(
    conn: &mut Connection,
    spool_id: &str,
    location: Option<String>,
) -> WriteResult<Option<String>> {
    let spool = parse_id(spool_id, "Spulen")?;
    in_tx(conn, |tx| p::unload_spool(tx, spool, location.as_deref()))
}
pub fn rename_printer(conn: &mut Connection, printer_id: String, name: String) -> WriteResult<()> {
    let id = parse_id(&printer_id, "Drucker")?;
    in_tx(conn, |tx| p::rename_printer(tx, id, &name))
}
pub fn reorder_printers(conn: &mut Connection, ids: Vec<String>) -> WriteResult<()> {
    let ids = ids
        .iter()
        .map(|id| parse_id(id, "Drucker"))
        .collect::<WriteResult<Vec<_>>>()?;
    in_tx(conn, |tx| p::reorder_printers(tx, &ids))
}
pub fn delete_printer(conn: &mut Connection, printer_id: String) -> WriteResult<usize> {
    let id = parse_id(&printer_id, "Drucker")?;
    in_tx(conn, |tx| p::delete_printer(tx, id))
}
pub fn add_unit(
    conn: &mut Connection,
    printer_id: String,
    kind: String,
    name: String,
    slot_count: Option<i64>,
) -> WriteResult<MaterialUnitDto> {
    let printer = parse_id(&printer_id, "Drucker")?;
    let id = in_tx(conn, |tx| {
        p::insert_unit(tx, printer, &kind, &name, slot_count)
    })?;
    p::list_units(conn)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|u| u.id == id)
        .map(unit_dto)
        .ok_or_else(|| "Einheit nach dem Anlegen nicht gefunden".to_string().into())
}
pub fn update_unit(
    conn: &mut Connection,
    unit_id: String,
    name: String,
    slot_count: Option<i64>,
    kind: Option<String>,
) -> WriteResult<usize> {
    let id = parse_id(&unit_id, "Einheit")?;
    in_tx(conn, |tx| {
        p::update_unit(tx, id, &name, slot_count, kind.as_deref())
    })
}
pub fn delete_unit(conn: &mut Connection, unit_id: String) -> WriteResult<usize> {
    let id = parse_id(&unit_id, "Einheit")?;
    in_tx(conn, |tx| p::delete_unit(tx, id))
}
pub fn reorder_units(
    conn: &mut Connection,
    printer_id: String,
    unit_ids: Vec<String>,
) -> WriteResult<()> {
    let printer = parse_id(&printer_id, "Drucker")?;
    let ids = unit_ids
        .iter()
        .map(|id| parse_id(id, "Einheit"))
        .collect::<WriteResult<Vec<_>>>()?;
    in_tx(conn, |tx| p::reorder_units(tx, printer, &ids))
}

pub(crate) fn validate_bed_geometry(details: &PrinterDetails) -> WriteResult<()> {
    let circle = match details.bed_shape.as_str() {
        "rect" => false,
        "circle" => true,
        _ => return Err(WriteError::coded(ErrorCode::PrinterBedShapeInvalid)),
    };
    if circle && (details.bed_x_mm.is_none() || details.bed_x_mm != details.bed_y_mm) {
        return Err(WriteError::coded(ErrorCode::PrinterCircleDimensionsInvalid));
    }
    if details.keep_outs.len() > 8 {
        return Err(WriteError::coded(ErrorCode::PrinterKeepOutLimit));
    }
    for zone in &details.keep_outs {
        if !(3..=64).contains(&zone.outline.len()) {
            return Err(WriteError::coded(ErrorCode::PrinterKeepOutPointCount));
        }
        if zone.outline.iter().flatten().any(|v| !v.is_finite()) {
            return Err(WriteError::coded(ErrorCode::PrinterKeepOutNonFinite));
        }
        let (Some(x), Some(y)) = (details.bed_x_mm, details.bed_y_mm) else {
            return Err(WriteError::coded(ErrorCode::PrinterKeepOutOutsideBed));
        };
        // Same frame as splitter-fit::KeepOut: circles are centred on (0, 0).
        if zone.outline.iter().any(|p| {
            if circle {
                p[0].hypot(p[1]) > x / 2.0
            } else {
                p[0] < 0.0 || p[1] < 0.0 || p[0] > x || p[1] > y
            }
        }) {
            return Err(WriteError::coded(ErrorCode::PrinterKeepOutOutsideBed));
        }
        if !simple_polygon(&zone.outline) {
            return Err(WriteError::coded(ErrorCode::PrinterKeepOutNotSimple));
        }
    }
    Ok(())
}

// shortcut: O(n²) f64 segment tests, not exact predicates; upgrade for sub-micron
// geometry. Reject touching non-neighbour edges, repeated vertices and zero area.
fn simple_polygon(p: &[[f64; 2]]) -> bool {
    fn cross(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }
    fn on(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
        cross(a, b, c).abs() <= 1e-9
            && (0..2).all(|i| c[i] >= a[i].min(b[i]) && c[i] <= a[i].max(b[i]))
    }
    let n = p.len();
    let mut area = 0.0;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        if p[i + 1..].contains(&a) {
            return false;
        }
        area += a[0] * b[1] - a[1] * b[0];
        // Adjacent edges may meet only at their shared vertex (no backtracking).
        let c = p[(i + 2) % n];
        if on(a, b, c) || on(b, c, a) {
            return false;
        }
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let (c, d) = (p[j], p[(j + 1) % n]);
            if on(a, b, c)
                || on(a, b, d)
                || on(c, d, a)
                || on(c, d, b)
                || (cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0)
            {
                return false;
            }
        }
    }
    area.abs() > 1e-9
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    fn details() -> PrinterDetails {
        PrinterDetails {
            bed_shape: "circle".into(),
            bed_x_mm: Some(200.0),
            bed_y_mm: Some(200.0),
            keep_outs: vec![
                KeepOutInput {
                    name: Some("Left".into()),
                    outline: vec![[-20.0, 0.0], [-10.0, 0.0], [-10.0, 10.0]],
                },
                KeepOutInput {
                    name: None,
                    outline: vec![[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]],
                },
            ],
            ..Default::default()
        }
    }
    fn rejected(d: PrinterDetails, code: ErrorCode) {
        let error = validate_printer_details(&d).unwrap_err();
        assert!(error.to_string().contains(code.as_str()), "{error}");
    }
    #[test]
    fn unknown_shape() {
        let mut d = details();
        d.bed_shape = "oval".into();
        rejected(d, ErrorCode::PrinterBedShapeInvalid);
    }
    #[test]
    fn unknown_nozzle_material() {
        let mut d = details();
        d.nozzle_material = "gold".into();
        rejected(d, ErrorCode::PrinterNozzleMaterialInvalid);
    }
    #[test]
    fn every_listed_nozzle_material_is_accepted() {
        for material in NOZZLE_MATERIALS {
            let mut d = details();
            d.nozzle_material = (*material).into();
            validate_printer_details(&d).unwrap();
        }
    }
    #[test]
    fn nozzle_material_is_stored_and_defaults_to_unknown() {
        let mut conn = crate::db::connect_in_memory().unwrap();
        let id = p::insert_printer_of_kind(&conn, "P", "filament").unwrap();
        assert_eq!(p::list_printers(&conn).unwrap()[0].nozzle_material, "unknown");
        let d = PrinterDetails {
            nozzle_material: "hardened_steel".into(),
            ..Default::default()
        };
        update_printer_details_with_conn(&mut conn, id, d).unwrap();
        assert_eq!(p::list_printers(&conn).unwrap()[0].nozzle_material, "hardened_steel");
        // An update without the field (an older client) resets to the default, never to garbage.
        let from_json: PrinterDetails = serde_json::from_str(r#"{"manufacturer":null,"model":null,"nozzleMm":0.4,"bedXMm":null,"bedYMm":null,"bedZMm":null}"#).unwrap();
        assert_eq!(from_json.nozzle_material, "unknown");
    }
    #[test]
    fn unequal_circle_axes() {
        let mut d = details();
        d.bed_y_mm = Some(199.0);
        rejected(d, ErrorCode::PrinterCircleDimensionsInvalid);
    }
    #[test]
    fn missing_circle_axes() {
        let mut d = details();
        d.bed_x_mm = None;
        d.bed_y_mm = None;
        rejected(d, ErrorCode::PrinterCircleDimensionsInvalid);
    }
    #[test]
    fn too_many_zones() {
        let mut d = details();
        d.keep_outs = vec![d.keep_outs[0].clone(); 9];
        rejected(d, ErrorCode::PrinterKeepOutLimit);
    }
    #[test]
    fn too_few_points() {
        let mut d = details();
        d.keep_outs[0].outline.pop();
        rejected(d, ErrorCode::PrinterKeepOutPointCount);
    }
    #[test]
    fn too_many_points() {
        let mut d = details();
        d.keep_outs[0].outline = vec![[0.0, 0.0]; 65];
        rejected(d, ErrorCode::PrinterKeepOutPointCount);
    }
    #[test]
    fn non_finite_points() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut d = details();
            d.keep_outs[0].outline[0][0] = v;
            rejected(d, ErrorCode::PrinterKeepOutNonFinite);
        }
    }
    #[test]
    fn outside_circle() {
        let mut d = details();
        d.keep_outs[0].outline[0] = [90.0, 90.0];
        rejected(d, ErrorCode::PrinterKeepOutOutsideBed);
    }
    #[test]
    fn outside_rectangle() {
        let mut d = details();
        d.bed_shape = "rect".into();
        rejected(d, ErrorCode::PrinterKeepOutOutsideBed);
    }
    #[test]
    fn missing_zone_dimensions() {
        let mut d = details();
        d.bed_shape = "rect".into();
        d.bed_x_mm = None;
        rejected(d, ErrorCode::PrinterKeepOutOutsideBed);
    }
    #[test]
    fn crossing_polygon() {
        let mut d = details();
        d.keep_outs[0].outline = vec![[0.0, 0.0], [20.0, 20.0], [0.0, 20.0], [20.0, 0.0]];
        rejected(d, ErrorCode::PrinterKeepOutNotSimple);
    }
    #[test]
    fn degenerate_and_touching_polygons() {
        for outline in [
            vec![[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]],
            vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 0.0]],
            vec![[0.0, 0.0], [20.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
        ] {
            let mut d = details();
            d.keep_outs[0].outline = outline;
            rejected(d, ErrorCode::PrinterKeepOutNotSimple);
        }
    }
    #[test]
    fn old_json_defaults() {
        let d: PrinterDetails = serde_json::from_str("{}").unwrap();
        assert_eq!(d.bed_shape, "rect");
        assert!(d.keep_outs.is_empty());
    }
    #[test]
    fn roundtrip_replacement_rollback_and_cascade() {
        let mut c = db::connect_in_memory().unwrap();
        let id = p::insert_printer(&c, "Delta").unwrap();
        update_printer_details_with_conn(&mut c, id, details()).unwrap();
        let printer = list_printers_with_conn(&c).unwrap().remove(0);
        assert_eq!(printer.bed_shape, "circle");
        assert_eq!(printer.keep_outs.len(), 2);
        assert_eq!(printer.keep_outs[0].outline, details().keep_outs[0].outline);
        assert_eq!(printer.keep_outs[0].name.as_deref(), Some("Left"));
        let before = serde_json::to_value(&printer).unwrap();
        assert_eq!(before["bedShape"], "circle");
        assert!(before["keepOuts"][0]["id"].is_string());
        c.execute_batch("CREATE TRIGGER refuse_zone BEFORE INSERT ON printer_keep_outs BEGIN SELECT RAISE(ABORT, 'test'); END;").unwrap();
        assert!(update_printer_details_with_conn(&mut c, id, details()).is_err());
        assert_eq!(
            serde_json::to_value(&list_printers_with_conn(&c).unwrap()[0]).unwrap(),
            before
        );
        c.execute_batch("DROP TRIGGER refuse_zone").unwrap();
        crate::write::web::update_printer_details(&mut c, id, PrinterDetails::default()).unwrap();
        assert!(list_printers_with_conn(&c).unwrap()[0].keep_outs.is_empty());
        crate::write::web::update_printer_details(&mut c, id, details()).unwrap();
        delete_printer(&mut c, id.to_string()).unwrap();
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM printer_keep_outs", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}
