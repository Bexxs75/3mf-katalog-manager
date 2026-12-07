//! Setup of a new printer in one transaction, and the printer photo.
use super::printers::*;
use super::web;
use crate::{db, read::manager as r};
use rusqlite::Connection;

const WEBP: &[u8] = b"RIFF\x04\x00\x00\x00WEBPVP8 ";

fn details() -> PrinterDetails {
    PrinterDetails {
        manufacturer: Some("Bambu Lab".into()),
        model: Some("X1 Carbon".into()),
        bed_x_mm: Some(256.0),
        bed_y_mm: Some(256.0),
        bed_z_mm: Some(256.0),
        ..Default::default()
    }
}
fn ams() -> NewUnit {
    NewUnit {
        kind: "bambu_ams".into(),
        name: "AMS".into(),
        slot_count: Some(4),
    }
}
fn counts(c: &Connection) -> (i64, i64) {
    let n = |table: &str| {
        c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    (n("printers"), n("material_units"))
}

#[test]
fn printer_details_and_units_are_created_together() {
    let mut c = db::connect_in_memory().unwrap();
    let printer = add_printer_with_setup(
        &mut c,
        "X1C",
        "Holder",
        "filament",
        Some(details()),
        &[ams()],
    )
    .unwrap();
    assert_eq!(printer.manufacturer.as_deref(), Some("Bambu Lab"));
    assert_eq!(printer.model.as_deref(), Some("X1 Carbon"));
    assert_eq!(printer.bed_x_mm, Some(256.0));
    let kinds: Vec<_> = printer.units.iter().map(|u| u.kind.as_str()).collect();
    assert_eq!(kinds, ["external", "bambu_ams"]);
    assert_eq!(counts(&c), (1, 2));
}

#[test]
fn a_refused_unit_leaves_no_printer_behind() {
    let mut c = db::connect_in_memory().unwrap();
    let bad = NewUnit {
        kind: "no_such_unit".into(),
        name: "X".into(),
        slot_count: None,
    };
    assert!(add_printer_with_setup(
        &mut c,
        "X1C",
        "Holder",
        "filament",
        Some(details()),
        &[ams(), bad]
    )
    .is_err());
    assert_eq!(
        counts(&c),
        (0, 0),
        "printer, holder, details and the first unit are rolled back"
    );
    // A resin printer takes no further unit.
    assert!(add_printer_with_setup(&mut c, "Saturn", "Vat", "resin", None, &[ams()]).is_err());
    assert_eq!(counts(&c), (0, 0));
}

#[test]
fn refused_details_create_nothing() {
    let mut c = db::connect_in_memory().unwrap();
    let too_big = PrinterDetails {
        bed_x_mm: Some(99_999.0),
        ..details()
    };
    assert!(
        add_printer_with_setup(&mut c, "X1C", "Holder", "filament", Some(too_big), &[]).is_err()
    );
    assert_eq!(counts(&c), (0, 0));
}

#[test]
fn a_failure_late_in_the_transaction_rolls_everything_back() {
    let mut c = db::connect_in_memory().unwrap();
    c.execute_batch(
        "CREATE TEMP TRIGGER reject_second_unit BEFORE INSERT ON material_units
         WHEN NEW.kind = 'bambu_ams' BEGIN SELECT RAISE(ABORT, 'test'); END;",
    )
    .unwrap();
    assert!(add_printer_with_setup(
        &mut c,
        "X1C",
        "Holder",
        "filament",
        Some(details()),
        &[ams()]
    )
    .is_err());
    assert_eq!(counts(&c), (0, 0));
}

#[test]
fn the_web_variant_is_one_transaction_too() {
    let mut c = db::connect_in_memory().unwrap();
    let created = web::add_printer_with_setup(
        &mut c,
        "X1C",
        "Holder",
        "filament",
        Some(details()),
        &[ams()],
    )
    .unwrap()
    .value;
    assert_eq!(created.units.len(), 2);
    let bad = NewUnit {
        kind: "no_such_unit".into(),
        name: "X".into(),
        slot_count: None,
    };
    assert!(web::add_printer_with_setup(
        &mut c,
        "B",
        "Holder",
        "filament",
        Some(details()),
        &[bad]
    )
    .is_err());
    assert_eq!(counts(&c), (1, 2));
}

#[test]
fn the_photo_can_be_set_and_removed_in_one_step() {
    let mut c = db::connect_in_memory().unwrap();
    let printer = add_printer_with_conn(&mut c, "X1C", "Holder", "filament").unwrap();
    assert_eq!(printer.image, None);
    let id: i64 = printer.id.parse().unwrap();

    set_printer_image_with_conn(&mut c, id, Some(WEBP)).unwrap();
    let stored = r::list_printers_with_conn(&c).unwrap();
    assert!(stored[0]
        .image
        .as_deref()
        .unwrap()
        .starts_with("data:image/webp;base64,"));

    set_printer_image_with_conn(&mut c, id, None).unwrap();
    assert_eq!(r::list_printers_with_conn(&c).unwrap()[0].image, None);
}

#[test]
fn a_wrong_or_oversized_photo_is_refused_and_the_old_one_stays() {
    let mut c = db::connect_in_memory().unwrap();
    let id: i64 = add_printer_with_conn(&mut c, "X1C", "Holder", "filament")
        .unwrap()
        .id
        .parse()
        .unwrap();
    set_printer_image_with_conn(&mut c, id, Some(WEBP)).unwrap();
    assert!(set_printer_image_with_conn(&mut c, id, Some(b"GIF89a...")).is_err());
    let mut big = WEBP.to_vec();
    big.resize(MAX_PRINTER_IMAGE_BYTES + 1, 0);
    assert!(set_printer_image_with_conn(&mut c, id, Some(&big)).is_err());
    assert!(decode_printer_image(&"A".repeat(MAX_PRINTER_IMAGE_BYTES * 2)).is_err());
    assert!(decode_printer_image("***").is_err());
    assert!(set_printer_image_with_conn(&mut c, 999, Some(WEBP)).is_err());
    assert!(r::list_printers_with_conn(&c).unwrap()[0].image.is_some());
}

#[test]
fn the_web_photo_command_checks_the_printer_and_the_format() {
    let mut c = db::connect_in_memory().unwrap();
    let id: i64 = web::add_printer(&mut c, "X1C", "Holder", "filament")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    web::set_printer_image(&mut c, id, Some(WEBP)).unwrap();
    assert!(web::set_printer_image(&mut c, id, Some(b"not an image")).is_err());
    assert!(web::set_printer_image(&mut c, 999, Some(WEBP)).is_err());
    web::set_printer_image(&mut c, id, None).unwrap();
    assert_eq!(r::list_printers_with_conn(&c).unwrap()[0].image, None);
}

#[test]
fn deleting_a_printer_takes_its_photo_along() {
    let mut c = db::connect_in_memory().unwrap();
    let id: i64 = add_printer_with_conn(&mut c, "X1C", "Holder", "filament")
        .unwrap()
        .id
        .parse()
        .unwrap();
    set_printer_image_with_conn(&mut c, id, Some(WEBP)).unwrap();
    delete_printer(&mut c, id.to_string()).unwrap();
    assert!(r::list_printers_with_conn(&c).unwrap().is_empty());
}
