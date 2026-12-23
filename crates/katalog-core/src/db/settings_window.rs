//! What the program remembers about its settings window: the size to open with and whether closing asks about it.
//! Plain `app_settings` entries, so there is no schema change.

use rusqlite::{params, Connection};

use super::error::DbError;
use super::printer_link::{get_setting, set_setting};

/// `app_settings` key of the remembered size, written as `<width>x<height>` in logical pixels.
pub const SETTING_SIZE: &str = "settings_window_size";
/// `app_settings` key of the close behavior: `ask`, `always` or `never`.
pub const SETTING_SIZE_MODE: &str = "settings_window_size_mode";

/// A remembered size outside these limits is a damaged or hand-edited value and counts as "nothing remembered".
pub const MIN_DIMENSION: u32 = 200;
pub const MAX_DIMENSION: u32 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeMode {
    /// Closing asks whether a changed size should be kept (the default).
    Ask,
    /// A changed size is kept without asking.
    Always,
    /// The window always opens in its standard size.
    Never,
}

impl SizeMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ask" => Some(Self::Ask),
            "always" => Some(Self::Always),
            "never" => Some(Self::Never),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Always => "always",
            Self::Never => "never",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

impl WindowSize {
    pub fn is_valid(self) -> bool {
        (MIN_DIMENSION..=MAX_DIMENSION).contains(&self.width) && (MIN_DIMENSION..=MAX_DIMENSION).contains(&self.height)
    }

    pub(super) fn parse(value: &str) -> Option<Self> {
        let (width, height) = value.split_once('x')?;
        let size = Self { width: width.parse().ok()?, height: height.parse().ok()? };
        size.is_valid().then_some(size)
    }

    pub(super) fn to_setting(self) -> String {
        format!("{}x{}", self.width, self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub mode: SizeMode,
    pub size: Option<WindowSize>,
}

pub fn get_prefs(conn: &Connection) -> Result<Prefs, DbError> {
    let mode = get_setting(conn, SETTING_SIZE_MODE)?.as_deref().and_then(SizeMode::parse).unwrap_or(SizeMode::Ask);
    let size = get_setting(conn, SETTING_SIZE)?.as_deref().and_then(WindowSize::parse);
    Ok(Prefs { mode, size })
}

pub fn set_mode(conn: &Connection, mode: SizeMode) -> Result<(), DbError> {
    set_setting(conn, SETTING_SIZE_MODE, mode.as_str())
}

/// Remembers the size; a size outside the limits is refused instead of stored.
pub fn set_size(conn: &Connection, size: WindowSize) -> Result<bool, DbError> {
    if !size.is_valid() {
        return Ok(false);
    }
    set_setting(conn, SETTING_SIZE, &size.to_setting())?;
    Ok(true)
}

/// Forgets the remembered size; the window opens in its standard size again.
pub fn reset_size(conn: &Connection) -> Result<(), DbError> {
    conn.execute("DELETE FROM app_settings WHERE key = ?1", params![SETTING_SIZE])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;

    #[test]
    fn defaults_to_asking_without_a_remembered_size() {
        let conn = connect_in_memory().unwrap();
        assert_eq!(get_prefs(&conn).unwrap(), Prefs { mode: SizeMode::Ask, size: None });
    }

    #[test]
    fn stores_size_and_mode_as_plain_settings() {
        let conn = connect_in_memory().unwrap();
        assert!(set_size(&conn, WindowSize { width: 900, height: 700 }).unwrap());
        set_mode(&conn, SizeMode::Always).unwrap();
        assert_eq!(get_setting(&conn, SETTING_SIZE).unwrap().as_deref(), Some("900x700"));
        assert_eq!(get_setting(&conn, SETTING_SIZE_MODE).unwrap().as_deref(), Some("always"));
        assert_eq!(get_prefs(&conn).unwrap(), Prefs { mode: SizeMode::Always, size: Some(WindowSize { width: 900, height: 700 }) });
    }

    #[test]
    fn reset_forgets_only_the_size() {
        let conn = connect_in_memory().unwrap();
        set_size(&conn, WindowSize { width: 900, height: 700 }).unwrap();
        set_mode(&conn, SizeMode::Never).unwrap();
        reset_size(&conn).unwrap();
        assert_eq!(get_prefs(&conn).unwrap(), Prefs { mode: SizeMode::Never, size: None });
        // Resetting again is harmless.
        reset_size(&conn).unwrap();
    }

    #[test]
    fn a_size_outside_the_limits_is_refused_and_not_stored() {
        let conn = connect_in_memory().unwrap();
        for (width, height) in [(0, 0), (199, 600), (600, 199), (20_001, 600), (600, 20_001)] {
            assert!(!set_size(&conn, WindowSize { width, height }).unwrap(), "{width}x{height}");
        }
        assert_eq!(get_setting(&conn, SETTING_SIZE).unwrap(), None);
    }

    #[test]
    fn damaged_values_count_as_nothing_remembered() {
        let conn = connect_in_memory().unwrap();
        for bad in ["", "900", "900x", "x700", "axb", "900x700x1", "-900x700", "50x50", "900 x 700"] {
            set_setting(&conn, SETTING_SIZE, bad).unwrap();
            assert_eq!(get_prefs(&conn).unwrap().size, None, "{bad:?}");
        }
        for bad in ["", "ASK", "yes", "1"] {
            set_setting(&conn, SETTING_SIZE_MODE, bad).unwrap();
            assert_eq!(get_prefs(&conn).unwrap().mode, SizeMode::Ask, "{bad:?}");
        }
    }

    #[test]
    fn mode_names_round_trip() {
        for mode in [SizeMode::Ask, SizeMode::Always, SizeMode::Never] {
            assert_eq!(SizeMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(SizeMode::parse("sometimes"), None);
    }
}
