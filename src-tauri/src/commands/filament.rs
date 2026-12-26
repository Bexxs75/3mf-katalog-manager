use super::*;

pub use katalog_core::read::manager::FilamentSpoolDto;
fn validate_color_hex(color_hex: &Option<String>) -> CmdResult<()> {
    katalog_core::write::manager::validate_color_hex(color_hex).map_err(Into::into)
}

fn validate_color_hexes(color_hexes: &[String]) -> CmdResult<()> {
    katalog_core::write::manager::validate_color_hexes(color_hexes).map_err(Into::into)
}

fn validate_spool_kind(kind: &str) -> CmdResult<()> {
    katalog_core::write::manager::validate_spool_kind(kind).map_err(Into::into)
}
// Only the tests build a DTO here; the commands get theirs from the shared read layer.
#[cfg(test)]
use katalog_core::read::manager::spool_record_to_dto;
#[cfg(test)]
fn filament_dto_to_record(spool: &FilamentSpoolDto) -> CmdResult<db::models::NewFilamentSpool> {
    katalog_core::write::manager::filament_dto_to_record(spool).map_err(Into::into)
}
#[tauri::command]
pub fn list_filament_spools(state: State<AppState>) -> CmdResult<Vec<FilamentSpoolDto>> {
    let conn = lock_db(&state)?;
    katalog_core::read::manager::list_filament_spools(&conn, true).map_err(Into::into)
}
#[tauri::command]
pub fn add_filament_spool(
    state: State<AppState>,
    spool: FilamentSpoolDto,
) -> CmdResult<FilamentSpoolDto> {
    validate_spool_kind(&spool.kind)?;
    validate_color_hex(&spool.color_hex)?;
    validate_color_hexes(&spool.color_hexes)?;
    let conn = lock_db(&state)?;
    katalog_core::write::manager::add_filament_spool(&conn, spool).map_err(Into::into)
}
/// Returns the freshly read DB state, not the caller's DTO: the color value is
/// normalized, and slot fields never change this way.
#[tauri::command]
pub fn update_filament_spool(
    state: State<AppState>,
    spool: FilamentSpoolDto,
) -> CmdResult<FilamentSpoolDto> {
    validate_spool_kind(&spool.kind)?;
    validate_color_hex(&spool.color_hex)?;
    validate_color_hexes(&spool.color_hexes)?;
    let conn = lock_db(&state)?;
    katalog_core::write::manager::update_filament_spool(&conn, spool).map_err(Into::into)
}
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn set_spool_print_temperatures(
    state: State<AppState>,
    ids: Vec<i64>,
    nozzle_temp_min: Option<i64>,
    nozzle_temp_max: Option<i64>,
    bed_temp_min: Option<i64>,
    bed_temp_max: Option<i64>,
    print_speed_min: Option<i64>,
    print_speed_max: Option<i64>,
    clear_print_speed: Option<bool>,
) -> CmdResult<()> {
    let conn = lock_db(&state)?;
    katalog_core::write::manager::set_spool_print_temperatures(
        &conn,
        katalog_core::write::manager::SpoolPrintTemperatures {
            ids,
            nozzle_temp_min,
            nozzle_temp_max,
            bed_temp_min,
            bed_temp_max,
            print_speed_min,
            print_speed_max,
            clear_print_speed: clear_print_speed.unwrap_or(false),
        },
    )
    .map(|_| ())
    .map_err(Into::into)
}
#[tauri::command]
pub fn delete_filament_spool(state: State<AppState>, spool_id: String) -> CmdResult<()> {
    let conn = lock_db(&state)?;
    katalog_core::write::manager::delete_filament_spool(&conn, spool_id).map_err(Into::into)
}

#[cfg(test)]
use katalog_core::write::manager::RESTOCK_MAX_COUNT;

/// Core logic lives in `katalog_core::write::manager` (shared with the web server).
pub(crate) fn restock_filament_spool_with_conn(
    conn: &mut Connection,
    template_id: &str,
    count: i64,
    weight: f64,
    price: Option<f64>,
    location: Option<String>,
) -> CmdResult<Vec<FilamentSpoolDto>> {
    katalog_core::write::manager::restock_filament_spool(
        conn,
        template_id,
        count,
        weight,
        price,
        location,
    )
    .map_err(Into::into)
}

/// "Restock". `async` + `spawn_blocking`: up to 20 inserts with an image blob
/// must not block the UI thread.
#[tauri::command]
pub async fn restock_filament_spool(
    app: tauri::AppHandle,
    template_id: String,
    count: i64,
    weight: f64,
    price: Option<f64>,
    location: Option<String>,
) -> CmdResult<Vec<FilamentSpoolDto>> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut conn = lock_db(&state)?;
        restock_filament_spool_with_conn(&mut conn, &template_id, count, weight, price, location)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn consume_resin_with_conn(
    conn: &mut Connection,
    spool_id: &str,
    amount_ml: f64,
) -> CmdResult<FilamentSpoolDto> {
    katalog_core::write::manager::consume_resin(conn, spool_id, amount_ml).map_err(Into::into)
}

#[tauri::command]
pub async fn consume_resin(
    app: tauri::AppHandle,
    spool_id: String,
    amount_ml: f64,
) -> CmdResult<FilamentSpoolDto> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut conn = lock_db(&state)?;
        consume_resin_with_conn(&mut conn, &spool_id, amount_ml)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Core logic of `check_filament` (test shell like other `*_with_conn`): loads the
/// slicer data of the models in the given order, all spools and the printer/unit
/// names of loaded spools. Unknown, deleted or invalid IDs are skipped.
pub(crate) fn check_filament_with_conn(
    conn: &Connection,
    file_ids: &[String],
) -> CmdResult<Vec<crate::filament_check::ModelCheck>> {
    katalog_core::read::manager::check_filament_with_conn(conn, file_ids).map_err(Into::into)
}

#[tauri::command]
pub fn check_filament(
    state: State<AppState>,
    file_ids: Vec<String>,
) -> CmdResult<Vec<crate::filament_check::ModelCheck>> {
    let conn = lock_db(&state)?;
    check_filament_with_conn(&conn, &file_ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_filament_reads_slice_info_spools_and_slots() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let file_id = crate::db::test_insert_minimal_file(&conn, "/tmp/check_filament.3mf", None)
            .expect("file");
        conn.execute(
            "UPDATE files SET slice_info_json = ?1 WHERE id = ?2",
            rusqlite::params![
                r##"{"total_weight_g":50,"plates":[{"plate_index":1,"weight_g":50,"filaments":[{"filament_type":"PLA","color":"#C0392B","used_g":50,"used_m":16}]}]}"##,
                file_id
            ],
        )
        .expect("slice");
        let spool_id = crate::db::insert_filament_spool(
            &conn,
            &crate::db::models::NewFilamentSpool {
                nozzle_temp_min: None,
                nozzle_temp_max: None,
                bed_temp_min: None,
                bed_temp_max: None,
                print_speed_min: None,
                print_speed_max: None,
                material: "PLA".to_string(),
                manufacturer: Some("Bambu".to_string()),
                color: Some("Rot".to_string()),
                location: Some("Regal A".to_string()),
                diameter_mm: 1.75,
                original_weight_g: 1000.0,
                remaining_weight_g: 640.0,
                price: None,
                image_png: None,
                color_hex: Some("#B03020".to_string()),
                color_hexes: Vec::new(),
                kind: "filament".to_string(),
            },
        )
        .expect("spool");
        let printer = crate::db::printers::insert_printer(&conn, "X1C").expect("printer");
        let unit = crate::db::printers::insert_unit(&conn, printer, "bambu_ams", "AMS 1", None)
            .expect("unit");
        crate::db::printers::load_spool(&conn, spool_id, unit, 1).expect("load");

        let result = check_filament_with_conn(
            &conn,
            &[
                file_id.to_string(),
                "999999".to_string(),
                "kaputt".to_string(),
            ],
        )
        .expect("check");

        assert_eq!(
            result.len(),
            1,
            "unbekannte und ungueltige IDs werden uebersprungen"
        );
        assert_eq!(result[0].file_id, file_id.to_string());
        assert_eq!(result[0].status, crate::filament_check::CheckStatus::Ok);
        let used = &result[0].needs[0].spools[0];
        assert_eq!(used.spool_id, spool_id.to_string());
        assert_eq!(
            used.slot,
            Some(crate::filament_check::SlotRef {
                printer: "X1C".into(),
                unit: "AMS 1".into(),
                slot_number: 2
            })
        );
        assert_eq!(used.location, None);
    }

    #[test]
    fn check_filament_reports_no_data_for_files_without_slice_info() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let file_id =
            crate::db::test_insert_minimal_file(&conn, "/tmp/no_slice.stl", None).expect("file");
        let result = check_filament_with_conn(&conn, &[file_id.to_string()]).expect("check");
        assert_eq!(result[0].status, crate::filament_check::CheckStatus::NoData);
    }

    #[test]
    fn check_filament_skips_a_soft_deleted_file() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let file_id =
            crate::db::test_insert_minimal_file(&conn, "/tmp/deleted.3mf", None).expect("file");
        conn.execute(
            "UPDATE files SET slice_info_json = ?1 WHERE id = ?2",
            rusqlite::params![
                r##"{"total_weight_g":50,"plates":[{"plate_index":1,"weight_g":50,"filaments":[{"filament_type":"PLA","color":"#C0392B","used_g":50,"used_m":16}]}]}"##,
                file_id
            ],
        )
        .expect("slice");
        crate::db::soft_delete_file(&conn, file_id, None, "2026-09-24T00:00:00Z")
            .expect("soft delete");

        let result = check_filament_with_conn(&conn, &[file_id.to_string()]).expect("check");

        assert!(
            result.is_empty(),
            "eine geloeschte Datei wird komplett uebersprungen"
        );
    }

    #[test]
    fn check_filament_reports_no_data_for_malformed_slice_info_json() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let file_id =
            crate::db::test_insert_minimal_file(&conn, "/tmp/kaputt.3mf", None).expect("file");
        conn.execute(
            "UPDATE files SET slice_info_json = ?1 WHERE id = ?2",
            rusqlite::params!["{das ist kein gueltiges json", file_id],
        )
        .expect("slice");

        let result = check_filament_with_conn(&conn, &[file_id.to_string()]).expect("check");

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].status, crate::filament_check::CheckStatus::NoData);
    }

    fn new_spool(kind: &str) -> crate::db::models::NewFilamentSpool {
        crate::db::models::NewFilamentSpool {
            nozzle_temp_min: None,
            nozzle_temp_max: None,
            bed_temp_min: None,
            bed_temp_max: None,
            print_speed_min: None,
            print_speed_max: None,
            material: "PLA".into(),
            manufacturer: None,
            color: None,
            location: Some("Regal 1".into()),
            diameter_mm: 1.75,
            original_weight_g: 1000.0,
            remaining_weight_g: 1000.0,
            price: None,
            image_png: None,
            color_hex: None,
            color_hexes: Vec::new(),
            kind: kind.into(),
        }
    }

    #[test]
    fn spool_image_is_validated_before_it_can_be_saved() {
        let mut spool = FilamentSpoolDto {
            nozzle_temp_min: None,
            nozzle_temp_max: None,
            bed_temp_min: None,
            bed_temp_max: None,
            print_speed_min: None,
            print_speed_max: None,
            id: "1".into(),
            material: "PLA".into(),
            manufacturer: None,
            color: None,
            location: None,
            diameter_mm: 1.75,
            original_weight_g: 1000.0,
            remaining_weight_g: 1000.0,
            price: None,
            image_png: None,
            color_hex: None,
            color_hexes: Vec::new(),
            home_location: None,
            unit_id: None,
            slot_index: None,
            kind: "filament".into(),
        };
        spool.image_png = Some("R0lGODlh".into());
        assert_eq!(
            filament_dto_to_record(&spool).unwrap_err().message,
            "imageUploadUnsupported"
        );
        spool.image_png = Some("iVBORw0KGgo=".into());
        assert!(filament_dto_to_record(&spool).is_ok());
        spool.image_png = Some("invalid base64!".into());
        assert_eq!(
            filament_dto_to_record(&spool).unwrap_err().message,
            "imageUploadUnreadable"
        );
    }

    #[test]
    fn kind_round_trips_through_insert_list_and_dto() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let id = crate::db::insert_filament_spool(&conn, &new_spool("resin")).expect("insert");
        let record = crate::db::get_filament_spool(&conn, id).expect("get");
        assert_eq!(record.kind, "resin");
        assert_eq!(
            crate::db::list_filament_spools(&conn).expect("list")[0].kind,
            "resin"
        );
        assert_eq!(spool_record_to_dto(record).kind, "resin");
    }

    #[test]
    fn a_dto_without_kind_defaults_to_filament() {
        let dto: FilamentSpoolDto = serde_json::from_value(serde_json::json!({
            "id": "", "material": "PLA", "manufacturer": null, "color": null, "location": null,
            "diameterMm": 1.75, "originalWeightG": 1000.0, "remainingWeightG": 1000.0,
            "price": null, "imagePng": null
        }))
        .expect("deserialize");
        assert_eq!(dto.kind, "filament");
    }

    #[test]
    fn unknown_kinds_are_rejected() {
        assert!(validate_spool_kind("filament").is_ok());
        assert!(validate_spool_kind("resin").is_ok());
        assert!(validate_spool_kind("pla").is_err());
        assert!(validate_spool_kind("").is_err());
    }

    #[test]
    fn a_spool_in_a_slot_cannot_become_resin_but_a_stored_one_can() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let loaded =
            crate::db::insert_filament_spool(&conn, &new_spool("filament")).expect("insert");
        let stored =
            crate::db::insert_filament_spool(&conn, &new_spool("filament")).expect("insert");
        let printer = crate::db::printers::insert_printer(&conn, "X1C").expect("printer");
        let unit = crate::db::printers::insert_unit(&conn, printer, "bambu_ams", "AMS 1", None)
            .expect("unit");
        crate::db::printers::load_spool(&conn, loaded, unit, 0).expect("load");

        assert!(crate::db::update_filament_spool(&conn, loaded, &new_spool("resin")).is_err());
        assert_eq!(
            crate::db::get_filament_spool(&conn, loaded)
                .expect("get")
                .kind,
            "filament"
        );

        crate::db::update_filament_spool(&conn, stored, &new_spool("resin")).expect("update");
        assert_eq!(
            crate::db::get_filament_spool(&conn, stored)
                .expect("get")
                .kind,
            "resin"
        );
    }

    fn restock_template(conn: &Connection, kind: &str) -> i64 {
        crate::db::insert_filament_spool(
            conn,
            &crate::db::models::NewFilamentSpool {
                nozzle_temp_min: None,
                nozzle_temp_max: None,
                bed_temp_min: None,
                bed_temp_max: None,
                print_speed_min: None,
                print_speed_max: None,
                material: "ABS-T".to_string(),
                manufacturer: Some("Prusament".to_string()),
                color: Some("Orange".to_string()),
                location: Some("Technik".to_string()),
                diameter_mm: 1.75,
                original_weight_g: 1000.0,
                remaining_weight_g: 120.0,
                price: Some(29.95),
                image_png: Some(vec![1, 2, 3]),
                color_hex: Some("#f07f1e".to_string()),
                color_hexes: Vec::new(),
                kind: kind.to_string(),
            },
        )
        .expect("template")
    }

    #[test]
    fn restock_creates_full_spools_in_storage_with_the_template_data() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let template = restock_template(&conn, "filament");
        // The template is loaded in a printer: slot and home location must NOT be copied.
        let printer = crate::db::printers::insert_printer(&conn, "X1C").expect("printer");
        let unit = crate::db::printers::insert_unit(&conn, printer, "bambu_ams", "AMS 1", None)
            .expect("unit");
        crate::db::printers::load_spool(&conn, template, unit, 0).expect("load");

        let created = restock_filament_spool_with_conn(
            &mut conn,
            &template.to_string(),
            3,
            750.04,
            Some(24.5),
            Some("  Regal B ".to_string()),
        )
        .expect("restock");

        assert_eq!(created.len(), 3);
        for spool in &created {
            assert_ne!(spool.id, template.to_string());
            assert_eq!(spool.kind, "filament");
            assert_eq!(spool.material, "ABS-T");
            assert_eq!(spool.manufacturer.as_deref(), Some("Prusament"));
            assert_eq!(spool.color.as_deref(), Some("Orange"));
            assert_eq!(spool.color_hex.as_deref(), Some("#f07f1e"));
            assert_eq!(spool.diameter_mm, 1.75);
            assert_eq!(
                spool.image_png.as_deref(),
                Some("AQID"),
                "Bild wird kopiert"
            );
            assert_eq!(spool.original_weight_g, 750.0, "auf 0,1 gerundet");
            assert_eq!(spool.remaining_weight_g, 750.0, "neue Spulen sind voll");
            assert_eq!(spool.price, Some(24.5));
            assert_eq!(
                spool.location.as_deref(),
                Some("Regal B"),
                "Lagerort getrimmt"
            );
            assert_eq!(spool.home_location, None);
            assert_eq!(spool.unit_id, None);
            assert_eq!(spool.slot_index, None);
        }
        let ids: std::collections::HashSet<_> = created.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids.len(), 3, "jede Spule bekommt einen eigenen Datensatz");
        assert_eq!(
            crate::db::list_filament_spools(&conn).expect("list").len(),
            4
        );
        let original = crate::db::get_filament_spool(&conn, template).expect("template");
        assert_eq!(
            original.remaining_weight_g, 120.0,
            "die Vorlage bleibt unveraendert"
        );
        assert_eq!(original.unit_id, Some(unit));
    }

    #[test]
    fn restock_of_a_resin_bottle_creates_resin_bottles() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let template = restock_template(&conn, "resin").to_string();

        let created = restock_filament_spool_with_conn(&mut conn, &template, 2, 500.0, None, None)
            .expect("restock");

        assert!(created
            .iter()
            .all(|s| s.kind == "resin" && s.remaining_weight_g == 500.0));
    }

    #[test]
    fn restock_accepts_the_upper_limit_and_stores_blank_location_and_missing_price_as_none() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let template = restock_template(&conn, "filament").to_string();

        let created = restock_filament_spool_with_conn(
            &mut conn,
            &template,
            RESTOCK_MAX_COUNT,
            1000.0,
            None,
            Some("   ".to_string()),
        )
        .expect("restock");

        assert_eq!(created.len(), 20);
        assert!(created
            .iter()
            .all(|s| s.location.is_none() && s.price.is_none()));
    }

    #[test]
    fn restock_rejects_invalid_input_and_creates_nothing() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let template = restock_template(&conn, "filament").to_string();

        for (count, weight, price) in [
            (0, 1000.0, None),
            (21, 1000.0, None),
            (1, 0.0, None),
            (1, 0.04, None),
            (1, -5.0, None),
            (1, f64::NAN, None),
            (1, 1000.0, Some(-1.0)),
            (1, 1000.0, Some(f64::NAN)),
            (1, 1000.0, Some(f64::INFINITY)),
        ] {
            let result =
                restock_filament_spool_with_conn(&mut conn, &template, count, weight, price, None);
            assert!(
                result.is_err(),
                "({count}, {weight}, {price:?}) muss abgelehnt werden"
            );
        }
        assert!(
            restock_filament_spool_with_conn(&mut conn, "kaputt", 1, 1000.0, None, None).is_err()
        );
        assert_eq!(
            crate::db::list_filament_spools(&conn).expect("list").len(),
            1
        );
    }

    #[test]
    fn restock_fails_with_a_clear_message_when_the_template_is_gone() {
        let mut conn = crate::db::connect_in_memory().expect("connect");

        let err = restock_filament_spool_with_conn(&mut conn, "999999", 2, 1000.0, None, None)
            .unwrap_err();

        assert_eq!(err.message, "spoolTemplateNotFound");
        assert!(crate::db::list_filament_spools(&conn)
            .expect("list")
            .is_empty());
    }

    #[test]
    fn restock_rolls_back_every_insert_when_one_fails() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let template = restock_template(&conn, "filament").to_string();
        // Makes the third new spool fail (1 template + 2 new = 3 rows).
        conn.execute_batch(
            "CREATE TEMP TRIGGER restock_fail BEFORE INSERT ON filament_spools
             WHEN (SELECT COUNT(*) FROM filament_spools) >= 3
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .expect("trigger");

        let result = restock_filament_spool_with_conn(&mut conn, &template, 5, 1000.0, None, None);

        assert!(result.is_err());
        assert_eq!(
            crate::db::list_filament_spools(&conn).expect("list").len(),
            1,
            "nichts halb angelegt: auch die zwei erfolgreichen Einfuegungen sind zurueckgerollt"
        );
    }

    fn remaining(conn: &Connection, id: i64) -> f64 {
        crate::db::get_filament_spool(conn, id)
            .expect("get")
            .remaining_weight_g
    }

    #[test]
    fn consume_resin_deducts_rounded_to_a_tenth() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let bottle = restock_template(&conn, "resin"); // 120 ml left

        let updated =
            consume_resin_with_conn(&mut conn, &bottle.to_string(), 45.44).expect("consume");

        assert_eq!(updated.remaining_weight_g, 74.6);
        assert_eq!(remaining(&conn, bottle), 74.6);
        assert_eq!(updated.original_weight_g, 1000.0, "Flaschengroesse bleibt");
    }

    #[test]
    fn consume_resin_never_goes_below_zero() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let bottle = restock_template(&conn, "resin");

        let updated =
            consume_resin_with_conn(&mut conn, &bottle.to_string(), 500.0).expect("consume");

        assert_eq!(updated.remaining_weight_g, 0.0);
    }

    #[test]
    fn consume_resin_rejects_invalid_amounts_filament_and_unknown_ids() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let bottle = restock_template(&conn, "resin");
        let spool = restock_template(&conn, "filament");

        for amount in [0.0, 0.04, -3.0, f64::NAN, f64::INFINITY] {
            assert!(
                consume_resin_with_conn(&mut conn, &bottle.to_string(), amount).is_err(),
                "{amount}"
            );
        }
        assert!(
            consume_resin_with_conn(&mut conn, &spool.to_string(), 10.0).is_err(),
            "nur Resin"
        );
        assert!(consume_resin_with_conn(&mut conn, "999999", 10.0).is_err());
        assert!(consume_resin_with_conn(&mut conn, "kaputt", 10.0).is_err());
        assert_eq!(remaining(&conn, bottle), 120.0, "nichts geaendert");
        assert_eq!(remaining(&conn, spool), 120.0, "nichts geaendert");
    }

    #[test]
    fn check_filament_ignores_resin_even_with_matching_material_and_color() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let file_id =
            crate::db::test_insert_minimal_file(&conn, "/tmp/resin_check.3mf", None).expect("file");
        conn.execute(
            "UPDATE files SET slice_info_json = ?1 WHERE id = ?2",
            rusqlite::params![
                r##"{"total_weight_g":50,"plates":[{"plate_index":1,"weight_g":50,"filaments":[{"filament_type":"PLA","color":"#C0392B","used_g":50,"used_m":16}]}]}"##,
                file_id
            ],
        )
        .expect("slice");
        crate::db::insert_filament_spool(
            &conn,
            &crate::db::models::NewFilamentSpool {
                nozzle_temp_min: None,
                nozzle_temp_max: None,
                bed_temp_min: None,
                bed_temp_max: None,
                print_speed_min: None,
                print_speed_max: None,
                material: "PLA".into(),
                manufacturer: None,
                color: Some("Rot".into()),
                location: None,
                diameter_mm: 1.75,
                original_weight_g: 1000.0,
                remaining_weight_g: 1000.0,
                price: None,
                image_png: None,
                color_hex: Some("#b03020".into()),
                color_hexes: Vec::new(),
                kind: "resin".into(),
            },
        )
        .expect("resin");

        let result = check_filament_with_conn(&conn, &[file_id.to_string()]).expect("check");

        assert_ne!(result[0].status, crate::filament_check::CheckStatus::Ok);
        assert!(
            result[0].needs[0].spools.is_empty(),
            "Resin darf nie als passende Spule auftauchen"
        );
    }

    /// A bottle in a resin printer's vat never counts for "Is there enough
    /// filament?" (and therefore the queue symbol) either.
    #[test]
    fn check_filament_ignores_a_bottle_in_a_resin_vat() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let file_id = crate::db::test_insert_minimal_file(&conn, "/tmp/resin_vat_check.3mf", None)
            .expect("file");
        conn.execute(
            "UPDATE files SET slice_info_json = ?1 WHERE id = ?2",
            rusqlite::params![
                r##"{"total_weight_g":50,"plates":[{"plate_index":1,"weight_g":50,"filaments":[{"filament_type":"PLA","color":"#C0392B","used_g":50,"used_m":16}]}]}"##,
                file_id
            ],
        )
        .expect("slice");
        let bottle = crate::db::insert_filament_spool(
            &conn,
            &crate::db::models::NewFilamentSpool {
                material: "PLA".into(),
                color_hex: Some("#b03020".into()),
                ..new_spool("resin")
            },
        )
        .expect("resin");
        let saturn =
            crate::db::printers::insert_printer_of_kind(&conn, "Saturn", "resin").expect("printer");
        let vat = crate::db::printers::insert_resin_vat(&conn, saturn, "Harzwanne").expect("vat");
        crate::db::printers::load_spool(&conn, bottle, vat, 0).expect("load");

        let result = check_filament_with_conn(&conn, &[file_id.to_string()]).expect("check");

        assert_ne!(result[0].status, crate::filament_check::CheckStatus::Ok);
        assert!(result[0].needs[0].spools.is_empty());
    }
    fn dto_with_colors(color_hex: Option<&str>, color_hexes: &[&str]) -> FilamentSpoolDto {
        FilamentSpoolDto {
            nozzle_temp_min: None,
            nozzle_temp_max: None,
            bed_temp_min: None,
            bed_temp_max: None,
            print_speed_min: None,
            print_speed_max: None,
            id: "".into(),
            material: "PLA".into(),
            manufacturer: None,
            color: None,
            location: None,
            diameter_mm: 1.75,
            original_weight_g: 1000.0,
            remaining_weight_g: 1000.0,
            price: None,
            image_png: None,
            color_hex: color_hex.map(String::from),
            color_hexes: color_hexes.iter().map(|c| c.to_string()).collect(),
            home_location: None,
            unit_id: None,
            slot_index: None,
            kind: "filament".into(),
        }
    }

    #[test]
    fn the_first_list_color_always_becomes_color_hex() {
        let conn = crate::db::connect_in_memory().expect("connect");
        // A stale single value sent next to the list must lose against the list.
        let record =
            filament_dto_to_record(&dto_with_colors(Some("#111111"), &["#AA0000", "#00bb00"]))
                .expect("record");
        assert_eq!(record.color_hex.as_deref(), Some("#aa0000"));
        assert_eq!(record.color_hexes, vec!["#aa0000", "#00bb00"]);
        let id = crate::db::insert_filament_spool(&conn, &record).expect("insert");
        let stored = crate::db::get_filament_spool(&conn, id).expect("get");
        assert_eq!(stored.color_hex.as_deref(), Some("#aa0000"));
        assert_eq!(stored.color_hexes, vec!["#aa0000", "#00bb00"]);

        // Editing the list moves the single colour with it.
        let edited =
            filament_dto_to_record(&dto_with_colors(Some("#aa0000"), &["#00bb00", "#aa0000"]))
                .expect("record");
        crate::db::update_filament_spool(&conn, id, &edited).expect("update");
        let stored = crate::db::get_filament_spool(&conn, id).expect("get");
        assert_eq!(stored.color_hex.as_deref(), Some("#00bb00"));
        assert_eq!(
            spool_record_to_dto(stored).color_hexes,
            vec!["#00bb00", "#aa0000"]
        );
    }

    #[test]
    fn an_empty_list_keeps_a_single_color_and_clears_an_old_list() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let multi = filament_dto_to_record(&dto_with_colors(None, &["#aa0000", "#00bb00"]))
            .expect("record");
        let id = crate::db::insert_filament_spool(&conn, &multi).expect("insert");

        let single =
            filament_dto_to_record(&dto_with_colors(Some("#123456"), &[])).expect("record");
        crate::db::update_filament_spool(&conn, id, &single).expect("update");
        let stored = crate::db::get_filament_spool(&conn, id).expect("get");
        assert_eq!(stored.color_hex.as_deref(), Some("#123456"));
        assert!(stored.color_hexes.is_empty(), "back to single-colour");
        let raw: Option<String> = conn
            .query_row("SELECT color_hexes FROM filament_spools", [], |r| r.get(0))
            .unwrap();
        assert_eq!(raw, None, "single-colour spools store NULL");
    }

    #[test]
    fn color_lists_are_validated() {
        let ok = |list: &[&str]| {
            validate_color_hexes(&list.iter().map(|c| c.to_string()).collect::<Vec<_>>()).is_ok()
        };
        assert!(ok(&[]));
        assert!(
            ok(&["#ff0000", "#ff0000", "#00ff00", "#0000ff"]),
            "four entries, duplicates allowed"
        );
        assert!(
            !ok(&["#ff0000", "#ff0000", "#00ff00", "#0000ff", "#000000"]),
            "five entries are too many"
        );
        assert!(!ok(&["#ff0000", "red"]));
        assert!(!ok(&["ff0000"]));
        assert!(!ok(&["#ff0000; DROP"]));
    }

    #[test]
    fn an_unreadable_stored_list_counts_as_single_color() {
        let conn = crate::db::connect_in_memory().expect("connect");
        let id = crate::db::insert_filament_spool(&conn, &new_spool("filament")).expect("insert");
        for bad in [
            "garbage",
            "[1,2]",
            r##"["#ff0000","x"]"##,
            r##"["#000000","#000000","#000000","#000000","#000000"]"##,
        ] {
            conn.execute("UPDATE filament_spools SET color_hexes = ?1", [bad])
                .unwrap();
            assert!(
                crate::db::get_filament_spool(&conn, id)
                    .expect("get")
                    .color_hexes
                    .is_empty(),
                "{bad}"
            );
        }
    }

    #[test]
    fn restock_copies_the_color_list() {
        let mut conn = crate::db::connect_in_memory().expect("connect");
        let template = filament_dto_to_record(&dto_with_colors(None, &["#aa0000", "#00bb00"]))
            .expect("record");
        let id = crate::db::insert_filament_spool(&conn, &template).expect("insert");
        let created =
            restock_filament_spool_with_conn(&mut conn, &id.to_string(), 1, 1000.0, None, None)
                .expect("restock");
        assert_eq!(created[0].color_hexes, vec!["#aa0000", "#00bb00"]);
        assert_eq!(created[0].color_hex.as_deref(), Some("#aa0000"));
    }

    #[test]
    fn a_dto_without_a_color_list_is_single_color() {
        let dto: FilamentSpoolDto = serde_json::from_value(serde_json::json!({
            "id": "", "material": "PLA", "manufacturer": null, "color": null, "location": null,
            "diameterMm": 1.75, "originalWeightG": 1000.0, "remainingWeightG": 1000.0,
            "price": null, "imagePng": null, "colorHex": "#aa0000"
        }))
        .expect("deserialize");
        assert!(dto.color_hexes.is_empty());
        assert_eq!(
            filament_dto_to_record(&dto).unwrap().color_hex.as_deref(),
            Some("#aa0000")
        );
    }
}
