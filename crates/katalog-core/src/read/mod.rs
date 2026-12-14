//! Read-side services. No initialization, cleanup, background jobs or writes.
mod dto;
mod error;
mod geometry;
mod plate_overview;
pub use dto::*;
pub use error::{GeometryErrorCode, ReadError};
pub use geometry::{
    encode_render_meshes, encode_render_meshes_with, geometry_io_error, get_model_geometry,
    get_model_geometry_or_thinned, get_model_geometry_with_limits, get_splitter_geometry,
    load_geometry_source, load_render_meshes, load_render_meshes_with_limits, open_geometry_file,
    GeometrySource, MAX_PREVIEW_TRIANGLES, PREVIEW_THINNED_TRIANGLES, SPLITTER_PREVIEW_TRIANGLES,
    SPLITTER_SOURCE_TRIANGLES,
};
pub use plate_overview::read_plate_overview;
pub type ReadResult<T> = Result<T, ReadError>;
use crate::{db, error_code::ErrorCode, threemf};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;

/// Slim projection of `ModelFileDto` for grid and list: without image blobs
/// and `tags`, which only the detail page loads via
/// `list_files_by_ids([id])`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSummaryDto {
    pub plate_count: Option<i64>,
    pub license: Option<String>,
    pub source_platform: Option<String>,
    pub source_model_id: Option<String>,
    pub source_profile_id: Option<String>,
    pub materials: Vec<MaterialDto>,
    pub estimated_weight_g: Option<f64>,
    pub weight_source: String,
    pub id: String,
    pub name: String,
    pub path: String,
    pub file_type: String,
    // Empty string = no folder, as in `ModelFileDto.folder_id` and the frontend.
    pub folder_id: String,
    pub file_size_bytes: i64,
    pub dimensions_mm: Option<[f64; 3]>,
    pub plate_dimensions: Option<Vec<crate::threemf::PlateDimensions>>,
    pub volume_cm3: Option<f64>,
    pub object_count: Option<i64>,
    pub imported_at: String,
    pub file_modified_at: Option<String>,
    pub print_status: String,
    pub favorite: bool,
    pub queue_position: Option<i64>,
    pub has_thumbnail: bool,
    pub has_render_snapshot: bool,
    pub creator: Option<String>,
    pub last_viewed_at: Option<String>,
    pub content_hash: Option<String>,
    /// `none` (not a 3MF) | `unread` (3MF without a row, or one a different reader wrote)
    /// | `sliced` | `no_slice_data` | `not_recognized` | `unreadable`.
    pub print_data_state: String,
    /// The few print facts the filter needs; only for a 3MF whose current-version row says
    /// `sliced` or `no_slice_data`. Left out otherwise (the client treats that as "not known").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_facts: Option<PrintFactsDto>,
}

/// Print facts of one file for the list. Every field is optional on purpose: a missing value is
/// left out, never sent as 0.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintFactsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printer_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer_height_mm: Option<f64>,
    /// `None` for a mixed or unknown nozzle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nozzle_mm: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nozzle_mixed: bool,
    /// Rows in `file_print_plates`.
    pub plate_count: u32,
    /// Sum of the known plate print times.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_seconds: Option<u64>,
    /// True when every plate has a time (then `print_seconds` is the whole print time).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub print_seconds_complete: bool,
    /// `#rrggbb`
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCountDto {
    pub label: String,
    pub count: i64,
    pub color_hue: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileImagesDto {
    pub id: String,
    pub thumbnail_image: Option<String>,
    pub render_snapshot_image: Option<String>,
    pub custom_image: Option<String>,
    /// Left out of this answer to respect the byte budget; ask for it again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deferred: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintLogEntryDto {
    pub id: String,
    pub printed_at: String,
    pub note: Option<String>,
    pub photo_image: Option<String>,
}

/// What the list shows about the print data of a file (see [`FileSummaryDto::print_data_state`]).
fn print_data_state(
    file_type: db::models::FileType,
    print_info: Option<&db::models::PrintInfoSummary>,
) -> String {
    let Some(expected) = file_type.expected_reader_version() else {
        return "none".to_string();
    };
    match print_info {
        Some(info) if info.reader_version == expected => info.slice_state.clone(),
        _ => "unread".to_string(),
    }
}

/// The print facts of a list row: only for a 3MF or G-code file whose row the current reader wrote and whose
/// state is `sliced` or `no_slice_data` (the other states hold no usable values).
fn print_facts(
    file_type: db::models::FileType,
    print_info: Option<&db::models::PrintInfoSummary>,
) -> Option<PrintFactsDto> {
    let expected = file_type.expected_reader_version()?;
    let info = print_info.filter(|i| i.reader_version == expected)?;
    if !matches!(info.slice_state.as_str(), "sliced" | "no_slice_data") {
        return None;
    }
    Some(PrintFactsDto {
        printer_model: info.printer_model.clone(),
        layer_height_mm: info.layer_height_mm,
        nozzle_mm: info.nozzle_mm,
        nozzle_mixed: info.nozzle_mixed,
        plate_count: info.plate_count,
        print_seconds: (info.timed_plate_count > 0)
            .then_some(info.sum_seconds)
            .flatten(),
        print_seconds_complete: info.plate_count > 0 && info.timed_plate_count == info.plate_count,
        colors: info.filament_colors.clone(),
    })
}

pub fn summary_to_dto(s: db::FileSummary) -> FileSummaryDto {
    let print_data_state = print_data_state(s.file_type, s.print_info.as_ref());
    let print_facts = print_facts(s.file_type, s.print_info.as_ref());
    let slice_info = s
        .slice_info_json
        .as_deref()
        .and_then(|json| serde_json::from_str::<threemf::SliceInfo>(json).ok());
    let (estimated_weight_g, weight_source) = match slice_info {
        Some(info) if !info.weight_unknown() => (Some(info.total_weight_g), "slicer"),
        _ => (
            estimate_weight_g(s.volume_cm3, s.materials.first().map(|m| m.name.as_str())),
            "estimated",
        ),
    };
    FileSummaryDto {
        license: s.license,
        source_platform: s.source_platform,
        source_model_id: s.source_model_id,
        source_profile_id: s.source_profile_id,
        estimated_weight_g,
        weight_source: weight_source.into(),
        materials: s
            .materials
            .into_iter()
            .map(|m| MaterialDto {
                name: m.name,
                display_color: m.display_color,
            })
            .collect(),
        id: s.id.to_string(),
        name: s.name,
        path: s.path,
        file_type: s.file_type.as_str().to_string(),
        folder_id: s.folder_id.map(|id| id.to_string()).unwrap_or_default(),
        file_size_bytes: s.file_size_bytes,
        dimensions_mm: s.dimensions_mm,
        plate_count: s.plate_count,
        plate_dimensions: s
            .plate_dimensions_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok()),
        volume_cm3: s.volume_cm3,
        object_count: s.object_count,
        imported_at: s.imported_at,
        file_modified_at: s.file_modified_at,
        print_status: s.print_status,
        favorite: s.favorite,
        queue_position: s.queue_position,
        has_thumbnail: s.has_thumbnail,
        has_render_snapshot: s.has_render_snapshot,
        creator: s.creator,
        last_viewed_at: s.last_viewed_at,
        content_hash: s.content_hash,
        print_data_state,
        print_facts,
    }
}

pub fn print_log_entry_to_dto(record: db::models::PrintLogEntryRecord) -> PrintLogEntryDto {
    PrintLogEntryDto {
        id: record.id.to_string(),
        printed_at: record.printed_at,
        note: record.note,
        photo_image: encode_image(record.photo_png),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: String,
    pub name: String,
    pub path: String,
    pub parent_id: Option<String>,
    pub count: i64,
    /// The directory is gone from disk. False also when that is unknown (root not readable).
    /// This read never touches the disk; the desktop adapter fills it in.
    pub missing: bool,
    /// Files may be moved into this folder. This read cannot tell; the web server clears it
    /// for folders the move would refuse as protected.
    pub move_target: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionDto {
    pub id: String,
    pub name: String,
    pub model_count: i64,
}

fn to_collection_dto(record: db::models::CollectionRecord) -> CollectionDto {
    CollectionDto {
        id: record.id.to_string(),
        name: record.name,
        model_count: record.model_count,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleMemberDto {
    pub file_id: String,
    pub position: i64,
    pub label: Option<String>,
    pub in_trash: bool,
}

/// A bundle of two or more files. The members come ordered by position; the first is the title model.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleDto {
    pub id: String,
    pub name: String,
    /// `variants` or `parts`.
    pub kind: String,
    pub created_at: String,
    pub members: Vec<BundleMemberDto>,
}

pub fn to_bundle_dto(record: db::bundles::BundleRecord) -> BundleDto {
    BundleDto {
        id: record.id.to_string(),
        name: record.name,
        kind: record.kind.as_str().to_string(),
        created_at: record.created_at,
        members: record
            .members
            .into_iter()
            .map(|m| BundleMemberDto {
                file_id: m.file_id.to_string(),
                position: m.position,
                label: m.label,
                in_trash: m.in_trash,
            })
            .collect(),
    }
}

pub fn list_file_summaries(conn: &Connection) -> ReadResult<Vec<FileSummaryDto>> {
    let summaries = db::list_file_summaries(conn).map_err(ReadError::from)?;
    Ok(summaries.into_iter().map(summary_to_dto).collect())
}

pub fn list_all_file_tags(conn: &Connection) -> ReadResult<HashMap<String, Vec<String>>> {
    let pairs = db::list_all_file_tags(conn).map_err(ReadError::from)?;
    let mut by_file: HashMap<String, Vec<String>> = HashMap::new();
    for (file_id, tag) in pairs {
        by_file.entry(file_id.to_string()).or_default().push(tag);
    }
    Ok(by_file)
}

pub fn list_files_by_ids(conn: &Connection, ids: Vec<String>) -> ReadResult<Vec<ModelFileDto>> {
    let parsed_ids: Vec<i64> = ids
        .iter()
        .map(|id| id.parse().map_err(|_| format!("invalid file id: {id}")))
        .collect::<Result<_, String>>()?;
    let files = db::list_files_by_ids(conn, &parsed_ids).map_err(ReadError::from)?;
    let spools = db::list_filament_spools(conn).map_err(ReadError::from)?;
    Ok(files.into_iter().map(|f| to_dto(f, &spools)).collect())
}

/// Whether tags are assigned automatically at all (on unless the stored value is "0").
pub fn get_auto_tagging(conn: &Connection) -> ReadResult<bool> {
    db::blocked_tags::auto_tagging_enabled(conn).map_err(ReadError::from)
}

/// The "what do you print with" choice and whether the question was already answered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintTechnologyDto {
    /// `filament`, `resin` or `both`; `both` until chosen.
    pub value: String,
    pub asked: bool,
}

pub fn get_print_technology(conn: &Connection) -> ReadResult<PrintTechnologyDto> {
    Ok(PrintTechnologyDto {
        value: db::print_technology::print_technology(conn)
            .map_err(ReadError::from)?
            .as_str()
            .to_string(),
        asked: db::print_technology::print_technology_asked(conn).map_err(ReadError::from)?,
    })
}

/// Tags the app would suggest for this model today. The catalog does not record
/// whether a tag was assigned automatically, so the detail view asks this to decide
/// which tags may be blocked. Uses the stored dimensions, which for multi-plate
/// models can differ slightly from the extent used at import.
pub fn suggested_auto_tags_with_conn(conn: &Connection, file_id: i64) -> ReadResult<Vec<String>> {
    let file = db::get_file(conn, file_id)
        .map_err(ReadError::from)?
        .ok_or_else(|| ReadError::coded(ErrorCode::FileNotFound))?;
    Ok(crate::tagging::suggest_tags(
        &crate::tagging::TaggingContext {
            file_name: &file.name,
            dimensions_mm: file.dimensions_mm,
            object_count: file.object_count,
            materials: &file.materials,
        },
    ))
}

/// Automatic tags the user has blocked, as stored (internal names, sorted).
pub fn list_blocked_auto_tags(conn: &Connection) -> ReadResult<Vec<String>> {
    db::blocked_tags::list_blocked_auto_tags(conn).map_err(ReadError::from)
}

pub fn list_tag_counts(conn: &Connection) -> ReadResult<Vec<TagCountDto>> {
    let tags = db::list_tag_counts(conn).map_err(ReadError::from)?;
    Ok(tags
        .into_iter()
        .map(|t| TagCountDto {
            label: t.name,
            count: t.count,
            color_hue: t.color_hue,
        })
        .collect())
}

pub fn list_print_log_entries(
    conn: &Connection,
    file_id: String,
) -> ReadResult<Vec<PrintLogEntryDto>> {
    let fid: i64 = file_id.parse().map_err(|_| "invalid file id".to_string())?;
    let entries = db::list_print_log_entries(conn, fid).map_err(ReadError::from)?;
    Ok(entries.into_iter().map(print_log_entry_to_dto).collect())
}

pub fn list_folders(conn: &Connection) -> ReadResult<Vec<FolderDto>> {
    let folders = db::list_folders(conn).map_err(ReadError::from)?;
    let files = db::list_files(conn).map_err(ReadError::from)?;

    fn is_descendant_or_self(
        folders: &[db::models::FolderRecord],
        candidate_id: i64,
        ancestor_id: i64,
    ) -> bool {
        if candidate_id == ancestor_id {
            return true;
        }
        let mut current = candidate_id;
        while let Some(f) = folders.iter().find(|f| f.id == current) {
            match f.parent_id {
                Some(pid) if pid == ancestor_id => return true,
                Some(pid) => current = pid,
                None => return false,
            }
        }
        false
    }

    let dtos = folders
        .iter()
        .map(|folder| {
            let count = files
                .iter()
                .filter(|f| {
                    f.folder_id
                        .is_some_and(|fid| is_descendant_or_self(&folders, fid, folder.id))
                })
                .count() as i64;
            FolderDto {
                id: folder.id.to_string(),
                name: folder.name.clone(),
                path: folder.path.clone(),
                parent_id: folder.parent_id.map(|id| id.to_string()),
                count,
                missing: false,
                move_target: true,
            }
        })
        .collect();

    Ok(dtos)
}

pub fn list_collections(conn: &Connection) -> ReadResult<Vec<CollectionDto>> {
    let collections = db::list_collections(conn).map_err(ReadError::from)?;
    Ok(collections.into_iter().map(to_collection_dto).collect())
}

/// The collections one model belongs to, sorted by name.
pub fn list_file_collections(conn: &Connection, file_id: String) -> ReadResult<Vec<CollectionDto>> {
    let fid: i64 = file_id.parse().map_err(|_| "invalid file id".to_string())?;
    let collections = db::list_collections_of_file(conn, fid).map_err(ReadError::from)?;
    Ok(collections.into_iter().map(to_collection_dto).collect())
}

/// Every bundle with at least one member (members in the trash included), oldest first.
pub fn list_bundles(conn: &Connection) -> ReadResult<Vec<BundleDto>> {
    let bundles = db::bundles::list_bundles(conn).map_err(ReadError::from)?;
    Ok(bundles.into_iter().map(to_bundle_dto).collect())
}

pub fn list_collection_files(
    conn: &Connection,
    collection_id: String,
) -> ReadResult<Vec<ModelFileDto>> {
    let cid: i64 = collection_id
        .parse()
        .map_err(|_| "invalid collection id".to_string())?;
    let ids = db::list_collection_file_ids(conn, cid).map_err(ReadError::from)?;
    let files = db::list_files_by_ids(conn, &ids).map_err(ReadError::from)?;
    let spools = db::list_filament_spools(conn).map_err(ReadError::from)?;
    Ok(files.into_iter().map(|f| to_dto(f, &spools)).collect())
}

pub fn list_trash(conn: &Connection) -> ReadResult<Vec<ModelFileDto>> {
    let files = db::list_trash(conn).map_err(ReadError::from)?;
    let spools = db::list_filament_spools(conn).map_err(ReadError::from)?;
    Ok(files.into_iter().map(|f| to_dto(f, &spools)).collect())
}

pub fn load_file_images(conn: &Connection, ids: &[i64]) -> ReadResult<Vec<db::FileImages>> {
    db::list_file_images(conn, ids).map_err(ReadError::from)
}

pub fn encode_file_images(images: Vec<db::FileImages>) -> Vec<FileImagesDto> {
    images
        .into_iter()
        .map(|images| FileImagesDto {
            id: images.id.to_string(),
            thumbnail_image: encode_image(images.thumbnail_png),
            render_snapshot_image: encode_image(images.render_snapshot_png),
            custom_image: encode_image(images.custom_image_png),
            deferred: false,
        })
        .collect()
}

/// Like [`encode_file_images`], but stops filling in pictures once the encoded size passes
/// `max_base64_bytes`; the remaining entries come back as `deferred` placeholders. The
/// first entry is always complete, so every request makes progress.
pub fn encode_file_images_budgeted(
    images: Vec<db::FileImages>,
    max_base64_bytes: usize,
) -> Vec<FileImagesDto> {
    let mut used = 0usize;
    let mut full = false;
    images
        .into_iter()
        .enumerate()
        .map(|(index, images)| {
            let raw: usize = [
                &images.thumbnail_png,
                &images.render_snapshot_png,
                &images.custom_image_png,
            ]
            .into_iter()
            .map(|png| png.as_ref().map_or(0, Vec::len))
            .sum();
            let size = raw.div_ceil(3) * 4;
            full |= index > 0 && used + size > max_base64_bytes;
            if full {
                return FileImagesDto {
                    id: images.id.to_string(),
                    thumbnail_image: None,
                    render_snapshot_image: None,
                    custom_image: None,
                    deferred: true,
                };
            }
            used += size;
            encode_file_images(vec![images]).remove(0)
        })
        .collect()
}

#[cfg(test)]
mod tests;

pub mod manager;
