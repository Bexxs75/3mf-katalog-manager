//! What the program remembers about choosing a model for the splitter: the size of its window, and how the list was
//! shown last. Plain `app_settings` entries, so there is no schema change.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::error::DbError;
use super::printer_link::{get_setting, set_setting};
use super::settings_window::WindowSize;

pub const SETTING_SIZE: &str = "model_picker_size";
pub const SETTING_VIEW: &str = "model_picker_view";

const SORTS: [&str; 5] = ["name", "modified", "imported", "size", "vol"];
const VIEWS: [&str; 2] = ["3d", "image"];
/// Far more than any real id or number of open folders; keeps a faulty page from filling the settings table.
const MAX_ID_LEN: usize = 64;
const MAX_EXPANDED: usize = 20_000;

/// The same fields as `ChooserPrefs` in `src/lib/modelChooser.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct View {
    pub folder: String,
    pub sort: String,
    pub ascending: bool,
    pub subfolders: bool,
    pub tree_width: u32,
    pub list_width: u32,
    pub view: String,
    pub expanded: Option<Vec<String>>,
}

impl View {
    pub fn is_valid(&self) -> bool {
        let id = |value: &String| !value.is_empty() && value.len() <= MAX_ID_LEN;
        id(&self.folder)
            && SORTS.contains(&self.sort.as_str())
            && VIEWS.contains(&self.view.as_str())
            && (170..=420).contains(&self.tree_width)
            && (220..=480).contains(&self.list_width)
            && self.expanded.as_ref().is_none_or(|ids| ids.len() <= MAX_EXPANDED && ids.iter().all(id))
    }
}

/// `None` when nothing usable is stored: the page then starts with its defaults.
pub fn get_view(conn: &Connection) -> Result<Option<View>, DbError> {
    Ok(get_setting(conn, SETTING_VIEW)?.and_then(|json| serde_json::from_str::<View>(&json).ok()).filter(View::is_valid))
}

/// Remembers the view; one with a value outside the limits is refused (`false`) instead of stored.
pub fn set_view(conn: &Connection, view: &View) -> Result<bool, DbError> {
    if !view.is_valid() {
        return Ok(false);
    }
    let Ok(json) = serde_json::to_string(view) else { return Ok(false) };
    set_setting(conn, SETTING_VIEW, &json)?;
    Ok(true)
}

pub fn get_size(conn: &Connection) -> Result<Option<WindowSize>, DbError> {
    Ok(get_setting(conn, SETTING_SIZE)?.as_deref().and_then(WindowSize::parse))
}

/// Remembers the window size; a size outside the limits is refused (`false`) instead of stored.
pub fn set_size(conn: &Connection, size: WindowSize) -> Result<bool, DbError> {
    if !size.is_valid() {
        return Ok(false);
    }
    set_setting(conn, SETTING_SIZE, &size.to_setting())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;

    fn view() -> View {
        View { folder: "all".into(), sort: "size".into(), ascending: false, subfolders: true, tree_width: 232, list_width: 304, view: "3d".into(), expanded: Some(vec!["7".into()]) }
    }

    #[test]
    fn view_and_size_come_back_as_stored() {
        let conn = connect_in_memory().unwrap();
        assert_eq!(get_view(&conn).unwrap(), None);
        assert_eq!(get_size(&conn).unwrap(), None);
        assert!(set_view(&conn, &view()).unwrap());
        assert!(set_size(&conn, WindowSize { width: 1200, height: 800 }).unwrap());
        assert_eq!(get_view(&conn).unwrap(), Some(view()));
        assert_eq!(get_size(&conn).unwrap(), Some(WindowSize { width: 1200, height: 800 }));
    }

    #[test]
    fn a_value_outside_the_limits_is_refused_and_not_stored() {
        let conn = connect_in_memory().unwrap();
        for bad in [
            View { folder: String::new(), ..view() },
            View { folder: "x".repeat(65), ..view() },
            View { sort: "path".into(), ..view() },
            View { view: "video".into(), ..view() },
            View { tree_width: 169, ..view() },
            View { list_width: 481, ..view() },
            View { expanded: Some(vec![String::new()]), ..view() },
            View { expanded: Some(vec!["1".into(); MAX_EXPANDED + 1]), ..view() },
        ] {
            assert!(!set_view(&conn, &bad).unwrap());
        }
        assert!(!set_size(&conn, WindowSize { width: 10, height: 10 }).unwrap());
        assert_eq!(get_setting(&conn, SETTING_VIEW).unwrap(), None);
        assert_eq!(get_setting(&conn, SETTING_SIZE).unwrap(), None);
    }

    #[test]
    fn damaged_values_count_as_nothing_remembered() {
        let conn = connect_in_memory().unwrap();
        for bad in ["", "{", "[]", r#"{"folder":"all"}"#] {
            set_setting(&conn, SETTING_VIEW, bad).unwrap();
            assert_eq!(get_view(&conn).unwrap(), None, "{bad:?}");
        }
        set_setting(&conn, SETTING_SIZE, "1x1").unwrap();
        assert_eq!(get_size(&conn).unwrap(), None);
    }
}
