use super::error::DbError;
use crate::error_code::ErrorCode;
use rusqlite::{params, Connection};

/// Longest creator text, counted in UTF-16 units like the input field's maxLength.
pub const MAX_CREATOR_UNITS: usize = 200;

/// Cleans a hand-typed creator the same way for the desktop and the web: line breaks, tabs and
/// other control characters can never end up in a card or filter list, runs of blanks collapse,
/// and an empty result clears the value. Too long text is refused instead of cut, so a typo
/// never silently loses the end of a name.
pub fn normalize_creator(creator: Option<&str>) -> Result<Option<String>, DbError> {
    let Some(raw) = creator else { return Ok(None) };
    let spaced: String = raw.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let cleaned = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    super::error::validate_text_length(&cleaned, MAX_CREATOR_UNITS, ErrorCode::TextTooLong)?;
    Ok(if cleaned.is_empty() { None } else { Some(cleaned) })
}

/// Sets (or clears, for an empty value) the creator of all given models in one transaction: a
/// missing model rolls back the whole selection. Only this hand-set path and the first import
/// write the column; a rescan never touches it, so a hand-set or cleared value stays.
pub fn set_creator(conn: &mut Connection, ids: &[i64], creator: Option<&str>) -> Result<(), DbError> {
    let creator = normalize_creator(creator)?;
    let tx = conn.transaction()?;
    for id in ids {
        if tx.execute("UPDATE files SET creator = ?1 WHERE id = ?2 AND deleted_at IS NULL", params![creator, id])? != 1 {
            return Err(DbError::Other(format!("Modell {id} wurde nicht gefunden")));
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_flattens_control_characters_and_clears_empty_values() {
        assert_eq!(normalize_creator(None).unwrap(), None);
        assert_eq!(normalize_creator(Some("")).unwrap(), None);
        assert_eq!(normalize_creator(Some(" \t\r\n ")).unwrap(), None);
        assert_eq!(normalize_creator(Some("  Jane\n Doe\t\u{0}Studio ")).unwrap().as_deref(), Some("Jane Doe Studio"));
        assert_eq!(normalize_creator(Some("Ärger & Söhne")).unwrap().as_deref(), Some("Ärger & Söhne"));
    }

    #[test]
    fn normalize_limits_the_length_in_utf16_units() {
        assert!(normalize_creator(Some(&"é".repeat(200))).is_ok());
        assert!(matches!(normalize_creator(Some(&"é".repeat(201))), Err(DbError::Coded { code: ErrorCode::TextTooLong, .. })));
        // Padding is trimmed before counting.
        assert!(normalize_creator(Some(&format!("  {}  ", "a".repeat(200)))).is_ok());
        // A character outside the basic plane counts twice, like in the input field.
        assert!(normalize_creator(Some(&"😀".repeat(101))).is_err());
        assert!(normalize_creator(Some(&"😀".repeat(100))).is_ok());
    }

    #[test]
    fn set_creator_sets_clears_and_rolls_back_the_whole_selection() {
        let mut conn = super::super::repository::connect_in_memory().unwrap();
        let first = super::super::test_insert_minimal_file(&conn, "/one.3mf", None).unwrap();
        let second = super::super::test_insert_minimal_file(&conn, "/two.3mf", None).unwrap();
        let creator = |conn: &Connection, id| super::super::get_file(conn, id).unwrap().unwrap().creator;
        set_creator(&mut conn, &[first, second], Some("  Jane  Doe ")).unwrap();
        assert_eq!(creator(&conn, first).as_deref(), Some("Jane Doe"));
        assert_eq!(creator(&conn, second).as_deref(), Some("Jane Doe"));
        assert!(set_creator(&mut conn, &[first, second + 1], Some("Max")).is_err());
        assert_eq!(creator(&conn, first).as_deref(), Some("Jane Doe"), "a missing model undoes the others");
        assert!(set_creator(&mut conn, &[first], Some(&"a".repeat(201))).is_err());
        assert_eq!(creator(&conn, first).as_deref(), Some("Jane Doe"));
        for value in [None, Some(""), Some("   ")] {
            set_creator(&mut conn, &[first], Some("Max")).unwrap();
            set_creator(&mut conn, &[first], value).unwrap();
            assert_eq!(creator(&conn, first), None);
        }
        assert_eq!(creator(&conn, second).as_deref(), Some("Jane Doe"));
    }

    #[test]
    fn set_creator_ignores_trashed_models() {
        let mut conn = super::super::repository::connect_in_memory().unwrap();
        let id = super::super::test_insert_minimal_file(&conn, "/one.3mf", None).unwrap();
        conn.execute("UPDATE files SET deleted_at = '2026-01-01T00:00:00Z' WHERE id = ?1", [id]).unwrap();
        assert!(set_creator(&mut conn, &[id], Some("Max")).is_err());
    }
}
