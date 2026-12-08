//! Strict operations. Checks and mutations share an IMMEDIATE transaction.
use super::{Connection, WriteError, WriteResult, MAX_CUSTOM_IMAGE_BYTES};
use crate::{db, error_code::ErrorCode, read};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
#[derive(Debug)]
pub struct Outcome<T> {
    pub value: T,
    pub changes: u64,
}
pub(super) fn outcome<T>(value: T, changes: u64) -> Outcome<T> {
    Outcome { value, changes }
}
/// Rejected input (HTTP 422 on the server), identified by a registered code.
pub(super) fn invalid(code: ErrorCode) -> WriteError {
    WriteError::coded(code)
}
/// Like `invalid`, with the values the translated text needs (numbers, never words).
pub(super) fn invalid_with(
    code: ErrorCode,
    params: impl IntoIterator<Item = impl ToString>,
) -> WriteError {
    WriteError::coded_with(code, params)
}
fn missing() -> WriteError {
    WriteError::coded_not_found(ErrorCode::EntryNotFound)
}
pub(super) fn transaction<T>(
    c: &mut Connection,
    f: impl FnOnce(&Connection) -> WriteResult<Outcome<T>>,
) -> WriteResult<Outcome<T>> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = f(&tx)?;
    tx.commit()?;
    Ok(result)
}
pub(super) fn exists(c: &Connection, table: &str, id: i64) -> WriteResult<()> {
    let sql = match table {
        "files" => "SELECT 1 FROM files WHERE id=?1 AND deleted_at IS NULL",
        "all_files" => "SELECT 1 FROM files WHERE id=?1",
        "collections" => "SELECT 1 FROM collections WHERE id=?1",
        "bundles" => "SELECT 1 FROM bundles WHERE id=?1",
        "print_log" => "SELECT 1 FROM print_log WHERE id=?1",
        "filament_spools" => "SELECT 1 FROM filament_spools WHERE id=?1",
        "printers" => "SELECT 1 FROM printers WHERE id=?1",
        "material_units" => "SELECT 1 FROM material_units WHERE id=?1",
        _ => unreachable!(),
    };
    if c.query_row(sql, [id], |_| Ok(())).optional()?.is_none() {
        return Err(if table == "bundles" {
            WriteError::coded_not_found(ErrorCode::BundleNotFound)
        } else {
            missing()
        });
    }
    Ok(())
}
fn nonempty(value: &str) -> WriteResult<()> {
    if value.trim().is_empty() {
        return Err(invalid(ErrorCode::TextEmpty));
    }
    Ok(())
}
fn length(value: &str, max: usize) -> WriteResult<()> {
    if value.chars().count() > max {
        return Err(invalid_with(ErrorCode::TextTooLong, [max]));
    }
    Ok(())
}
fn count(ids: usize) -> WriteResult<()> {
    if ids > 500 {
        return Err(invalid_with(ErrorCode::ReqIdsTooMany, [500]));
    }
    Ok(())
}
/// Highest number of different tags, of tags on one file, of collections and of models in one
/// collection that the web may create. They bound what a (logged-in) client can add to the
/// catalog; the desktop is not limited by them.
pub const MAX_TAGS: i64 = 5000;
pub const MAX_TAGS_PER_FILE: i64 = 100;
pub const MAX_COLLECTIONS: i64 = 500;
pub const MAX_COLLECTION_FILES: i64 = 10000;
/// Refuses with `WebLimitReached` when `sql` (a COUNT) already shows `max` or more.
fn below(c: &Connection, sql: &str, args: impl rusqlite::Params, max: i64) -> WriteResult<()> {
    let n: i64 = c.query_row(sql, args, |r| r.get(0))?;
    if n >= max {
        return Err(invalid_with(ErrorCode::WebLimitReached, [max]));
    }
    Ok(())
}
fn file_update(
    c: &mut Connection,
    id: i64,
    f: impl FnOnce(&Connection) -> Result<(), db::error::DbError>,
) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "files", id)?;
        f(c)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn set_favorite(c: &mut Connection, id: i64, favorite: bool) -> WriteResult<Outcome<()>> {
    file_update(c, id, |c| db::set_favorite(c, id, favorite))
}
pub fn set_print_status(c: &mut Connection, id: i64, status: &str) -> WriteResult<Outcome<()>> {
    if !matches!(status, "not_printed" | "printed") {
        return Err(invalid(ErrorCode::InvalidPrintStatus));
    }
    file_update(c, id, |c| db::set_print_status(c, id, status))
}
pub fn mark_file_viewed(c: &mut Connection, id: i64) -> WriteResult<Outcome<()>> {
    file_update(c, id, |c| db::mark_file_viewed(c, id))
}
pub fn remove_from_queue(c: &mut Connection, id: i64) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "all_files", id)?;
        db::set_queue_position(c, id, None)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn add_to_queue(c: &mut Connection, id: i64) -> WriteResult<Outcome<i64>> {
    transaction(c, |c| {
        exists(c, "files", id)?;
        let current: Option<i64> =
            c.query_row("SELECT queue_position FROM files WHERE id=?1", [id], |r| {
                r.get(0)
            })?;
        if let Some(position) = current {
            return Ok(outcome(position, 0));
        }
        let next = db::max_queue_position(c)?
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| invalid(ErrorCode::PositionTooLarge))?;
        db::set_queue_position(c, id, Some(next))?;
        Ok(outcome(next, c.changes()))
    })
}
pub fn add_tag(c: &mut Connection, id: i64, tag: &str) -> WriteResult<Outcome<()>> {
    nonempty(tag)?;
    db::error::validate_text_length(tag, 100, ErrorCode::TagNameTooLong)?;
    let name = crate::tagging::canonical_tag(tag);
    transaction(c, |c| {
        exists(c, "files", id)?;
        // Quotas count only what this call would newly create; a tag that is already there
        // (or already on the file) is never refused, so adding it again stays harmless.
        let on_file: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM file_tags JOIN tags ON tags.id=tag_id WHERE file_id=?1 AND tags.name=?2)",
            params![id, name],
            |r| r.get(0),
        )?;
        if !on_file {
            below(
                c,
                "SELECT COUNT(*) FROM file_tags WHERE file_id=?1",
                [id],
                MAX_TAGS_PER_FILE,
            )?;
            let known: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM tags WHERE name=?1)",
                [&name],
                |r| r.get(0),
            )?;
            if !known {
                below(c, "SELECT COUNT(*) FROM tags", [], MAX_TAGS)?;
            }
        }
        db::add_tag_to_file(c, id, &name)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn remove_tag(c: &mut Connection, id: i64, tag: &str) -> WriteResult<Outcome<()>> {
    nonempty(tag)?;
    transaction(c, |c| {
        exists(c, "files", id)?;
        c.execute("DELETE FROM file_tags WHERE file_id=?1 AND tag_id IN (SELECT id FROM tags WHERE name=?2)", params![id,tag])?;
        let changes = c.changes();
        c.execute(
            "DELETE FROM tags WHERE name=?1 AND id NOT IN (SELECT tag_id FROM file_tags)",
            [tag],
        )?;
        Ok(outcome((), changes))
    })
}
// Resolve stored names exactly, like remove_tag (including old ambiguous aliases).
fn tag_id(c: &Connection, name: &str) -> WriteResult<i64> {
    c.query_row("SELECT id FROM tags WHERE name=?1", [name], |r| r.get(0))
        .optional()?
        .ok_or_else(missing)
}
fn tag_model_count(c: &Connection, id: i64) -> WriteResult<u64> {
    Ok(c.query_row(
        "SELECT COUNT(*) FROM file_tags WHERE tag_id=?1",
        [id],
        |r| r.get::<_, i64>(0),
    )? as u64)
}

pub fn rename_tag(c: &mut Connection, source: &str, name: &str) -> WriteResult<Outcome<u64>> {
    if name.trim().is_empty() {
        return Err(invalid(ErrorCode::TagNameEmpty));
    }
    db::error::validate_text_length(name, 100, ErrorCode::TagNameTooLong)?;
    let name = crate::tagging::canonical_tag(name);
    transaction(c, |c| {
        let source_id = tag_id(c, source)?;
        if source == name {
            return Err(invalid(ErrorCode::TagNameUnchanged));
        }
        if c.query_row("SELECT id FROM tags WHERE name=?1", [&name], |r| {
            r.get::<_, i64>(0)
        })
        .optional()?
        .is_some()
        {
            return Err(invalid(ErrorCode::TagNameExists));
        }
        let count = tag_model_count(c, source_id)?;
        db::rename_tag(c, source_id, &name)?;
        Ok(outcome(count, count))
    })
}

pub fn merge_tags(c: &mut Connection, source: &str, target: &str) -> WriteResult<Outcome<u64>> {
    nonempty(source)?;
    nonempty(target)?;
    transaction(c, |c| {
        let source_id = tag_id(c, source)?;
        let target_id = tag_id(c, target)?;
        if source_id == target_id {
            return Err(invalid(ErrorCode::TagNameUnchanged));
        }
        let count = tag_model_count(c, source_id)?;
        db::merge_tags(c, source_id, target_id)?;
        Ok(outcome(count, count))
    })
}

/// The switch for automatic tags. Only the switch itself is written: existing tags,
/// manual tags and the block list stay untouched, and no file is read or moved.
pub fn set_auto_tagging(c: &mut Connection, enabled: bool) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        db::blocked_tags::set_auto_tagging_enabled(c, enabled)?;
        Ok(outcome((), c.changes()))
    })
}
/// Adds a tag to the block list. The name is normalized by the shared catalog
/// logic (length, control characters, language aliases) and the list is capped
/// there. Blocking a tag that is already blocked succeeds and changes nothing, so
/// a repeated request is idempotent. `changes` counts the rows really added.
pub fn block_auto_tag(c: &mut Connection, tag: &str) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        let before = blocked_count(c)?;
        db::blocked_tags::block_auto_tag(c, tag)?;
        Ok(outcome((), (blocked_count(c)? - before).max(0) as u64))
    })
}
/// Takes a tag off the block list; an entry that is not there is not an error
/// (idempotent). `changes` counts the rows really removed.
pub fn unblock_auto_tag(c: &mut Connection, tag: &str) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        let before = blocked_count(c)?;
        db::blocked_tags::unblock_auto_tag(c, tag)?;
        Ok(outcome((), (before - blocked_count(c)?).max(0) as u64))
    })
}
fn blocked_count(c: &Connection) -> WriteResult<i64> {
    Ok(c.query_row("SELECT COUNT(*) FROM blocked_auto_tags", [], |r| r.get(0))?)
}
pub fn set_source_url(
    c: &mut Connection,
    id: i64,
    url: Option<String>,
) -> WriteResult<Outcome<()>> {
    if url
        .as_ref()
        .is_some_and(|u| u.chars().any(char::is_control))
    {
        return Err(invalid(ErrorCode::InvalidSourceUrl));
    }
    let url = url.map(|u| u.trim().to_owned()).filter(|u| !u.is_empty());
    if let Some(url) = &url {
        length(url, 2048)?;
        let scheme = url.split_once("://").map(|(scheme, _)| scheme);
        if !scheme
            .is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"))
        {
            return Err(invalid(ErrorCode::InvalidSourceUrl));
        }
    }
    file_update(c, id, |c| db::set_source_url(c, id, url.as_deref()))
}
/// The existing license operation owns its transaction and checks every UPDATE.
/// Do not wrap it: its rollback guarantee covers races after these prechecks too.
pub fn set_license(
    c: &mut Connection,
    ids: &[i64],
    license: Option<&str>,
) -> WriteResult<Outcome<()>> {
    count(ids.len())?;
    // The database text names the limit in German; the interface words it from the code.
    db::licenses::validate_license(license)
        .map_err(|_| invalid_with(ErrorCode::LicenseInvalid, [200]))?;
    for &id in ids {
        exists(c, "files", id)?;
    }
    db::licenses::set_license(c, ids, license)?;
    // Each successful main UPDATE affects exactly one row (enforced by licenses).
    Ok(outcome((), ids.len() as u64))
}
/// Like the license operation: one transaction for the whole selection, checked before and inside.
pub fn set_creator(
    c: &mut Connection,
    ids: &[i64],
    creator: Option<&str>,
) -> WriteResult<Outcome<()>> {
    count(ids.len())?;
    db::creators::normalize_creator(creator)?;
    for &id in ids {
        exists(c, "files", id)?;
    }
    db::creators::set_creator(c, ids, creator)?;
    Ok(outcome((), ids.len() as u64))
}
pub fn add_print_log_entry(
    c: &mut Connection,
    id: i64,
    printed_at: String,
    note: Option<String>,
    photo_base64: Option<String>,
) -> WriteResult<Outcome<read::PrintLogEntryDto>> {
    use base64::Engine;
    length(&printed_at, 64)?;
    if chrono::DateTime::parse_from_rfc3339(&printed_at).is_err() {
        return Err(invalid(ErrorCode::InvalidPrintTime));
    }
    if let Some(note) = &note {
        length(note, 4000)?;
    }
    let photo_png = photo_base64
        .map(|s| {
            base64::engine::general_purpose::STANDARD
                .decode(s)
                .map_err(|_| invalid(ErrorCode::InvalidPhoto))
        })
        .transpose()?;
    if photo_png
        .as_ref()
        .is_some_and(|p| p.len() > MAX_CUSTOM_IMAGE_BYTES)
    {
        return Err(WriteError::expected("imageUploadTooLarge"));
    }
    if let Some(photo) = &photo_png {
        super::validate_image_format(photo)?;
    }
    transaction(c, |c| {
        exists(c, "files", id)?;
        let entry = db::models::NewPrintLogEntry {
            file_id: id,
            printed_at,
            note,
            photo_png,
        };
        let key = db::insert_print_log_entry(c, &entry)?;
        let changes = c.changes();
        let entry = db::list_print_log_entries(c, id)?
            .into_iter()
            .find(|e| e.id == key)
            .ok_or_else(missing)?;
        Ok(outcome(read::print_log_entry_to_dto(entry), changes))
    })
}
pub fn delete_print_log_entry(c: &mut Connection, id: i64) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "print_log", id)?;
        db::delete_print_log_entry(c, id)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn create_collection(
    c: &mut Connection,
    name: &str,
) -> WriteResult<Outcome<read::CollectionDto>> {
    nonempty(name)?;
    length(name, 120)?;
    transaction(c, |c| {
        below(c, "SELECT COUNT(*) FROM collections", [], MAX_COLLECTIONS)?;
        let id = db::create_collection(c, name, &chrono::Utc::now().to_rfc3339())?;
        Ok(outcome(
            read::CollectionDto {
                id: id.to_string(),
                name: name.into(),
                model_count: 0,
            },
            c.changes(),
        ))
    })
}
pub fn rename_collection(c: &mut Connection, id: i64, name: &str) -> WriteResult<Outcome<()>> {
    nonempty(name)?;
    length(name, 120)?;
    transaction(c, |c| {
        exists(c, "collections", id)?;
        db::rename_collection(c, id, name)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn delete_collection(c: &mut Connection, id: i64) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "collections", id)?;
        db::delete_collection(c, id)?;
        Ok(outcome((), c.changes()))
    })
}
pub fn add_files_to_collection(
    c: &mut Connection,
    cid: i64,
    ids: &[i64],
) -> WriteResult<Outcome<()>> {
    count(ids.len())?;
    transaction(c, |c| {
        exists(c, "collections", cid)?;
        for &id in ids {
            exists(c, "files", id)?;
        }
        // Only models that are not yet in the collection count towards the limit.
        let mut fresh = 0;
        for (index, id) in ids.iter().enumerate() {
            if ids[..index].contains(id) {
                continue;
            }
            let member: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM collection_files WHERE collection_id=?1 AND file_id=?2)",
                params![cid, id],
                |r| r.get(0),
            )?;
            fresh += i64::from(!member);
        }
        let members: i64 = c.query_row(
            "SELECT COUNT(*) FROM collection_files WHERE collection_id=?1",
            [cid],
            |r| r.get(0),
        )?;
        if members + fresh > MAX_COLLECTION_FILES {
            return Err(invalid_with(
                ErrorCode::WebLimitReached,
                [MAX_COLLECTION_FILES],
            ));
        }
        let mut next = db::max_collection_position(c, cid)?.unwrap_or(-1);
        let mut changes = 0;
        for &id in ids {
            next = next
                .checked_add(1)
                .ok_or_else(|| invalid(ErrorCode::PositionTooLarge))?;
            db::add_file_to_collection(c, cid, id, next)?;
            changes += c.changes();
        }
        Ok(outcome((), changes))
    })
}
pub fn remove_file_from_collection(
    c: &mut Connection,
    cid: i64,
    id: i64,
) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "collections", cid)?;
        exists(c, "all_files", id)?;
        db::remove_file_from_collection(c, cid, id)?;
        Ok(outcome((), c.changes()))
    })
}
fn bundle_kind(text: &str) -> WriteResult<db::bundles::BundleKind> {
    db::bundles::BundleKind::parse(text).ok_or_else(|| invalid(ErrorCode::BundleKindInvalid))
}
fn bundle_dto(c: &Connection, id: i64) -> WriteResult<read::BundleDto> {
    db::bundles::get_bundle(c, id)?
        .map(read::to_bundle_dto)
        .ok_or_else(|| WriteError::coded_not_found(ErrorCode::BundleNotFound))
}
/// Bundles are catalog metadata only: no file is moved, renamed or deleted.
pub fn create_bundle(
    c: &mut Connection,
    name: &str,
    kind: &str,
    ids: &[i64],
) -> WriteResult<Outcome<read::BundleDto>> {
    create_bundle_with(c, name, kind, ids, None, false)
}
/// `create_bundle` with member labels and the restore mode of "Undo" (see the desktop variant).
pub fn create_bundle_with(
    c: &mut Connection,
    name: &str,
    kind: &str,
    ids: &[i64],
    labels: Option<Vec<String>>,
    restore: bool,
) -> WriteResult<Outcome<read::BundleDto>> {
    count(ids.len())?;
    let kind = bundle_kind(kind)?;
    transaction(c, |c| {
        let created_at = chrono::Utc::now().to_rfc3339();
        let (id, joined) = if restore {
            let members = super::restore_members(ids, labels)?;
            let (id, left_out) = db::bundles::restore_bundle(c, name, kind, &members, &created_at)?;
            (id, ids.len() - left_out)
        } else {
            let id = db::bundles::create_bundle(c, name, kind, ids, &created_at)?;
            if let Some(labels) = labels {
                db::bundles::label_members(c, ids, &labels)?;
            }
            (id, ids.len())
        };
        Ok(outcome(bundle_dto(c, id)?, joined as u64))
    })
}
pub fn update_bundle(
    c: &mut Connection,
    id: i64,
    name: Option<&str>,
    kind: Option<&str>,
) -> WriteResult<Outcome<()>> {
    let kind = kind.map(bundle_kind).transpose()?;
    transaction(c, |c| {
        exists(c, "bundles", id)?;
        db::bundles::update_bundle(c, id, name, kind)?;
        Ok(outcome(
            (),
            u64::from(name.is_some()) + u64::from(kind.is_some()),
        ))
    })
}
pub fn add_files_to_bundle(
    c: &mut Connection,
    id: i64,
    ids: &[i64],
) -> WriteResult<Outcome<read::BundleDto>> {
    count(ids.len())?;
    transaction(c, |c| {
        exists(c, "bundles", id)?;
        db::bundles::add_files_to_bundle(c, id, ids)?;
        Ok(outcome(bundle_dto(c, id)?, ids.len() as u64))
    })
}
pub fn remove_files_from_bundle(c: &mut Connection, ids: &[i64]) -> WriteResult<Outcome<()>> {
    count(ids.len())?;
    transaction(c, |c| {
        let removed = db::bundles::remove_files_from_bundle(c, ids)?;
        Ok(outcome((), removed as u64))
    })
}
pub fn dissolve_bundle(c: &mut Connection, id: i64) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "bundles", id)?;
        db::bundles::dissolve_bundle(c, id)?;
        Ok(outcome((), 1))
    })
}
pub fn update_bundle_member(
    c: &mut Connection,
    file_id: i64,
    label: Option<&str>,
    make_title: Option<bool>,
) -> WriteResult<Outcome<()>> {
    transaction(c, |c| {
        exists(c, "all_files", file_id)?;
        db::bundles::update_bundle_member(c, file_id, label, make_title.unwrap_or(false))?;
        Ok(outcome(
            (),
            u64::from(label.is_some()) + u64::from(make_title == Some(true)),
        ))
    })
}
fn reorder(
    c: &mut Connection,
    cid: Option<i64>,
    updates: &[(i64, i64)],
) -> WriteResult<Outcome<()>> {
    count(updates.len())?;
    transaction(c, |c| {
        if let Some(cid) = cid {
            exists(c, "collections", cid)?;
        }
        for &(id, _) in updates {
            let member: bool = if let Some(cid) = cid {
                c.query_row("SELECT EXISTS(SELECT 1 FROM collection_files JOIN files ON files.id=file_id WHERE collection_id=?1 AND file_id=?2 AND deleted_at IS NULL)", params![cid,id], |r| r.get(0))?
            } else {
                c.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE id=?1 AND queue_position IS NOT NULL AND deleted_at IS NULL)", [id], |r| r.get(0))?
            };
            if !member {
                return Err(invalid(ErrorCode::NotAListMember));
            }
        }
        let mut changes = 0;
        for &(id, position) in updates {
            if let Some(cid) = cid {
                db::set_collection_position(c, cid, id, position)?;
            } else {
                db::set_queue_position(c, id, Some(position))?;
            }
            changes += c.changes();
        }
        Ok(outcome((), changes))
    })
}
pub fn reorder_queue(c: &mut Connection, updates: &[(i64, i64)]) -> WriteResult<Outcome<()>> {
    reorder(c, None, updates)
}
pub fn reorder_collection(
    c: &mut Connection,
    cid: i64,
    updates: &[(i64, i64)],
) -> WriteResult<Outcome<()>> {
    reorder(c, Some(cid), updates)
}
#[cfg(test)]
#[path = "web_tests.rs"]
mod tests;

pub use super::web_manager::*;

/// Maximum padded Base64 encoding of a permitted snapshot, checked before decoding.
pub const MAX_RENDER_SNAPSHOT_BASE64_BYTES: usize = MAX_CUSTOM_IMAGE_BYTES.div_ceil(3) * 4;

pub fn set_render_snapshot(
    c: &mut Connection,
    id: i64,
    image_base64: &str,
) -> WriteResult<Outcome<()>> {
    use base64::Engine;
    transaction(c, |c| {
        exists(c, "files", id)?;
        if image_base64.len() > MAX_RENDER_SNAPSHOT_BASE64_BYTES {
            return Err(WriteError::expected("imageUploadTooLarge"));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image_base64)
            .map_err(|_| WriteError::expected("imageUploadUnreadable"))?;
        if bytes.len() > MAX_CUSTOM_IMAGE_BYTES {
            return Err(WriteError::expected("imageUploadTooLarge"));
        }
        super::validate_image_format(&bytes)?;
        db::set_render_snapshot_png(c, id, &bytes)?;
        Ok(outcome((), c.changes()))
    })
}

/// Own cover image chosen in the browser. Error texts are the translatable codes the
/// desktop picker uses, so the UI shows the same wording in both targets.
pub fn set_custom_image(
    c: &mut Connection,
    id: i64,
    image_base64: &str,
) -> WriteResult<Outcome<()>> {
    use base64::Engine;
    transaction(c, |c| {
        exists(c, "files", id)?;
        // Checked before decoding so an oversized string never allocates its decoded copy.
        if image_base64.len() > MAX_RENDER_SNAPSHOT_BASE64_BYTES {
            return Err(WriteError::expected("imageUploadTooLarge"));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image_base64)
            .map_err(|_| WriteError::expected("imageUploadUnreadable"))?;
        if bytes.len() > MAX_CUSTOM_IMAGE_BYTES {
            return Err(WriteError::expected("imageUploadTooLarge"));
        }
        super::validate_image_format(&bytes)?;
        db::set_custom_image_png(c, id, &bytes)?;
        Ok(outcome((), c.changes()))
    })
}

/// Remove catalog records only; filesystem ownership remains with the upload journal.
pub fn remove_files_from_catalog(c: &mut Connection, ids: &[i64]) -> WriteResult<Outcome<usize>> {
    if ids.len() > 200 {
        return Err(invalid_with(ErrorCode::ReqIdsTooMany, [200]));
    }
    if ids.iter().any(|id| *id <= 0) {
        return Err(invalid(ErrorCode::InvalidCatalogId));
    }
    transaction(c, |c| {
        let removed = crate::catalog_removal::remove_files_in(c, ids).map_err(|e| match e {
            // The server answers a missing model with 404, not 422.
            db::error::DbError::Coded {
                code: ErrorCode::ModelNotFoundOrTrashed,
                ..
            } => WriteError::coded_not_found(ErrorCode::ModelNotFoundOrTrashed),
            // Database failures keep the plain wording this API always used.
            db::error::DbError::Sqlite(e) => e.into(),
            other => other.into(),
        })?;
        Ok(outcome(removed, removed as u64))
    })
}

// Web file operations use short DB callbacks, unlike the DB-only commands above.
#[cfg(target_os = "linux")]
pub use crate::fsops::{
    fs_delete_file_permanently, fs_delete_files, fs_empty_trash, fs_move_files_to_folder,
    fs_rename_file, fs_restore_file,
};

#[cfg(target_os = "linux")]
pub use crate::fsops::{
    fs_create_folder, fs_folder_removal_summary, fs_move_folder, fs_remove_folder_from_catalog,
    fs_rename_folder,
};
