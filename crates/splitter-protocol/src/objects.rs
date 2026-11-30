//! The figures (build objects) of a file, and limiting a request to some of them.
//!
//! An engine that lists [`crate::cmd::LIST_OBJECTS`] and [`crate::cmd::SELECT_OBJECTS`] in its
//! capabilities lets the catalog work on single figures of a file that holds several: the catalog
//! writes the chosen figures into a file of their own with `select_objects` and hands that file
//! to the operation. Older engines do not list them; the catalog then works on the whole file.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListObjectsArgs {
    pub input: String,
}

/// One build object, as the other operations name it (`objectId`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInfo {
    pub object_id: u32,
    /// Name from the slicer's project data or the object itself; none when the file has none.
    #[serde(default)]
    pub name: Option<String>,
    /// Build plate (1-based, as the slicer counts); none for files without plates.
    #[serde(default)]
    pub plate: Option<u32>,
    /// Triangles of the figure's printable parts as the file holds them (before paint is
    /// subdivided); none from older engines or when the figure could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triangles: Option<u64>,
    /// Modifiers, support blockers and support enforcers of the figure. They only change slicer
    /// settings; the operations leave them out. None when there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_volumes: Option<u32>,
    /// Negative volumes of the figure; the operations take them away from its shape, as the
    /// slicer does when printing. None when there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negative_volumes: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListObjectsResult {
    pub objects: Vec<ObjectInfo>,
}

/// Writes `input` with only the build objects `objectIds` as [`SELECTED_FILE`] into the empty
/// folder `outputDir`. Only 3MF projects can be limited this way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectObjectsArgs {
    pub input: String,
    #[serde(alias = "output_dir")]
    pub output_dir: String,
    #[serde(alias = "object_ids")]
    pub object_ids: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectObjectsResult {
    /// File name inside `outputDir` (never a path).
    pub file: String,
    /// Build objects the file keeps.
    pub objects: usize,
}

/// Name of the file `select_objects` writes.
pub const SELECTED_FILE: &str = "selected.3mf";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_info_defaults_missing_fields() {
        let info: ObjectInfo = serde_json::from_str(r#"{"objectId":3}"#).unwrap();
        assert_eq!(
            info,
            ObjectInfo {
                object_id: 3,
                name: None,
                plate: None,
                triangles: None,
                modifier_volumes: None,
                negative_volumes: None,
            }
        );
        let text = serde_json::to_string(&ObjectInfo {
            object_id: 2,
            name: Some("Kopf".into()),
            plate: Some(1),
            triangles: None,
            modifier_volumes: None,
            negative_volumes: None,
        })
        .unwrap();
        assert_eq!(text, r#"{"objectId":2,"name":"Kopf","plate":1}"#);
        // The count is an addition: older readers ignore it, older engines leave it out.
        let counted = serde_json::to_value(ObjectInfo {
            object_id: 2,
            name: None,
            plate: None,
            triangles: Some(5_673_026),
            modifier_volumes: Some(2),
            negative_volumes: None,
        })
        .unwrap();
        assert_eq!(counted["triangles"], 5_673_026);
        assert_eq!(counted["modifierVolumes"], 2);
        assert!(counted.get("negativeVolumes").is_none());
    }

    #[test]
    fn select_args_take_both_spellings() {
        let a: SelectObjectsArgs =
            serde_json::from_str(r#"{"input":"/a.3mf","outputDir":"/o","objectIds":[1,2]}"#)
                .unwrap();
        let b: SelectObjectsArgs =
            serde_json::from_str(r#"{"input":"/a.3mf","output_dir":"/o","object_ids":[1,2]}"#)
                .unwrap();
        assert_eq!(a, b);
        assert_eq!(a.object_ids, vec![1, 2]);
    }
}
