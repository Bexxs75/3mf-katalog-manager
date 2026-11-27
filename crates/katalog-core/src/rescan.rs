//! Re-reading a cataloged file from disk and overwriting everything derived from it.
//! The desktop reads the stored path as is; the web variant only reads files below the
//! configured roots and applies the same parser budgets as the upload import.
use crate::db::models::{
    FileRecord, FileType, MaterialRecord, NewFile, PrintInfoRecord, ScannedMetadataUpdate,
};
use crate::import::files::{
    compute_content_hash, disk_modified_at, is_resin_extension, read_web_model, step_metadata,
    WebImportLimits,
};
use crate::read::{to_dto, ModelFileDto};
use crate::{db, obj, safe_file, stl, threemf};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Reasons a rescan fails. None of the variants for the web carries a filesystem path, so
/// the transport can hand them out unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescanError {
    NotInCatalog,
    /// The stored path no longer exists (desktop keeps it for the user's message).
    Missing(String),
    Unsupported,
    /// STEP needs the OCCT reader, and this web server has no working one (or none free).
    StepUnavailable,
    /// The stored path is not below a configured root, or is a link/special file.
    Outside,
    TooLarge,
    Invalid,
    /// The file changed while it was read; a second attempt may succeed.
    Changed,
    Failed(String),
}

impl From<db::error::DbError> for RescanError {
    fn from(e: db::error::DbError) -> Self {
        Self::Failed(e.to_string())
    }
}

type Result<T> = std::result::Result<T, RescanError>;

fn load(conn: &Connection, id: i64) -> Result<FileRecord> {
    db::get_file(conn, id)?.ok_or(RescanError::NotInCatalog)
}

fn store(conn: &mut Connection, id: i64, update: &ScannedMetadataUpdate) -> Result<ModelFileDto> {
    db::update_scanned_metadata(conn, id, update)?;
    let file = load(conn, id)?;
    let spools = db::list_filament_spools(conn)?;
    Ok(to_dto(file, &spools))
}

fn materials(doc_materials: Vec<threemf::ThreeMfMaterial>) -> Vec<MaterialRecord> {
    doc_materials
        .into_iter()
        .map(|m| MaterialRecord {
            name: m.name,
            display_color: m.display_color,
        })
        .collect()
}

/// What the first, short step of a desktop rescan takes from the database: only the identity
/// and the stored path, nothing is read from disk yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RescanTarget {
    id: i64,
    stored_path: String,
}

impl RescanTarget {
    /// The stored path, for the caller's own message.
    pub fn stored_path(&self) -> &str {
        &self.stored_path
    }
}

/// Step 1 of the desktop rescan, short and under the database lock: loads the row and hands
/// out its identity and stored path. It reads nothing from disk, so the lock can be released
/// before the slow part starts.
pub fn begin_rescan(conn: &Connection, id: i64) -> Result<RescanTarget> {
    let existing = load(conn, id)?;
    Ok(RescanTarget {
        id,
        stored_path: existing.path,
    })
}

/// Step 2 of the desktop rescan, without any connection or lock: checks the stored path, takes
/// the file's identity first, then reads size and hash and parses the file. If the file is
/// missing it fails before anything else is touched.
pub fn read_rescan_target(target: &RescanTarget) -> Result<PreparedRescan> {
    let path = Path::new(&target.stored_path);
    if !path.exists() {
        return Err(RescanError::Missing(target.stored_path.clone()));
    }
    let failed = |e: &dyn std::fmt::Display| RescanError::Failed(e.to_string());
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase());
    let resin = extension.as_deref().is_some_and(is_resin_extension);
    if !resin
        && !matches!(
            extension.as_deref(),
            Some("3mf" | "stl" | "stp" | "step" | "obj" | "gcode" | "bgcode")
        )
    {
        return Err(RescanError::Unsupported);
    }

    let meta = std::fs::metadata(path).map_err(|e| failed(&e))?;
    let stamp = FileStamp::of(&meta);
    let file_size_bytes = meta.len() as i64;
    let content_hash = compute_content_hash(path).ok();
    let scanned = |dimensions_mm, volume_cm3, object_count| ScannedMetadataUpdate {
        dimensions_mm,
        volume_cm3,
        object_count,
        thumbnail_png: None,
        plate_count: None,
        plate_dimensions_json: None,
        slice_info_json: None,
        materials: Vec::new(),
        metadata: BTreeMap::new(),
        source: Default::default(),
        file_size_bytes,
        file_modified_at: disk_modified_at(path),
        content_hash: content_hash.clone(),
        print_info: None,
    };

    let update = match extension.as_deref() {
        Some("3mf") => {
            let doc = threemf::parse_3mf_file(path).map_err(|e| failed(&e))?;
            let source = threemf::source::detect_source(&doc.metadata);
            ScannedMetadataUpdate {
                source,
                thumbnail_png: doc.thumbnail_png,
                plate_count: doc.plate_count.map(|c| c as i64),
                plate_dimensions_json: doc
                    .plate_dimensions
                    .as_ref()
                    .and_then(|p| serde_json::to_string(p).ok()),
                slice_info_json: doc.slice_info.and_then(|s| serde_json::to_string(&s).ok()),
                print_info: doc.print_info.as_ref().map(|info| {
                    PrintInfoRecord::from_print_info(info, chrono::Utc::now().to_rfc3339())
                }),
                materials: materials(doc.materials),
                metadata: doc.metadata,
                ..scanned(
                    doc.dimensions_mm,
                    doc.volume_cm3,
                    Some(doc.object_count as i64),
                )
            }
        }
        Some("stl") => {
            let doc = stl::parse_stl_file(path).map_err(|e| failed(&e))?;
            scanned(doc.dimensions_mm, doc.volume_cm3, None)
        }
        Some("stp" | "step") => {
            let (dimensions_mm, volume_cm3, object_count) = step_metadata(path);
            scanned(dimensions_mm, volume_cm3, object_count)
        }
        Some("obj") => {
            let doc = obj::parse_obj_file(path).map_err(|e| failed(&e))?;
            scanned(doc.dimensions_mm, doc.volume_cm3, None)
        }
        Some("gcode" | "bgcode") => {
            let read = crate::gcode::import_gcode_file(path);
            ScannedMetadataUpdate {
                thumbnail_png: read.thumbnail_png,
                plate_count: read.plate_count,
                slice_info_json: read.slice_info_json,
                print_info: read.print_info,
                metadata: read.metadata,
                ..scanned(None, None, None)
            }
        }
        // Resin files carry no read data: a rescan only refreshes size, hash and time.
        _ if resin => scanned(None, None, None),
        _ => return Err(RescanError::Unsupported),
    };
    Ok(PreparedRescan {
        id: target.id,
        stored_path: target.stored_path.clone(),
        canonical: PathBuf::from(&target.stored_path),
        stamp,
        follow_links: true,
        update,
    })
}

/// Re-reads a cataloged file and overwrites all columns derived from it, e.g.
/// after it was re-sliced. If the file is missing, it aborts before the DB is
/// changed. The three steps in a row, for callers that do not need the split (tests).
pub fn rescan_file(conn: &mut Connection, id: i64) -> Result<ModelFileDto> {
    let target = begin_rescan(conn, id)?;
    let prepared = read_rescan_target(&target)?;
    apply_rescan(conn, prepared)
}

/// Opens the stored path only if its real location is below one of `roots`. The final
/// component must not be a link, and the handle is compared with the admitted
/// entry so a swap between check and open is detected.
fn open_below_roots(stored: &str, roots: &[PathBuf]) -> Result<(std::fs::File, PathBuf)> {
    let stored = Path::new(stored);
    let canonical = stored.canonicalize().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => RescanError::Missing(String::new()),
        _ => RescanError::Outside,
    })?;
    if !roots.iter().any(|root| {
        root.canonicalize()
            .is_ok_and(|root| canonical.starts_with(root))
    }) {
        return Err(RescanError::Outside);
    }
    let linked = std::fs::symlink_metadata(stored).map_err(|_| RescanError::Outside)?;
    if linked.file_type().is_symlink() {
        return Err(RescanError::Outside);
    }
    let admitted = std::fs::symlink_metadata(&canonical).map_err(|_| RescanError::Outside)?;
    if !admitted.is_file() {
        return Err(RescanError::Outside);
    }
    let file = safe_file::open_regular(&canonical).map_err(|_| RescanError::Outside)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata().map_err(|_| RescanError::Outside)?;
        if admitted.dev() != opened.dev() || admitted.ino() != opened.ino() {
            return Err(RescanError::Changed);
        }
    }
    Ok((file, canonical))
}

fn update_from(new_file: NewFile) -> ScannedMetadataUpdate {
    ScannedMetadataUpdate {
        file_modified_at: new_file.file_modified_at,
        dimensions_mm: new_file.dimensions_mm,
        volume_cm3: new_file.volume_cm3,
        object_count: new_file.object_count,
        thumbnail_png: new_file.thumbnail_png,
        plate_count: new_file.plate_count,
        plate_dimensions_json: new_file.plate_dimensions_json,
        slice_info_json: new_file.slice_info_json,
        materials: new_file.materials,
        metadata: new_file.metadata,
        file_size_bytes: new_file.file_size_bytes,
        content_hash: new_file.content_hash,
        source: new_file.source,
        print_info: new_file.print_info,
    }
}

/// Identity of the file as it was parsed. The short write step compares it again so a file
/// replaced or rewritten in between is never stored under stale metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub(crate) len: u64,
    pub(crate) modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    pub(crate) dev_ino: (u64, u64),
}

impl PreparedRescan {
    /// The resolved location that was read; for diagnostics and tests only, never sent out.
    pub fn canonical_path(&self) -> &Path {
        &self.canonical
    }
}

impl FileStamp {
    pub(crate) fn of(meta: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            dev_ino: (meta.dev(), meta.ino()),
        }
    }
}

/// Everything read from disk for a rescan, ready to be written without touching the disk
/// under the write lock.
pub struct PreparedRescan {
    id: i64,
    stored_path: String,
    canonical: PathBuf,
    stamp: FileStamp,
    /// The desktop reads the stored path as is, links included; the web variant never follows one.
    follow_links: bool,
    update: ScannedMetadataUpdate,
}

/// Step 1 of the web rescan, run without the write connection: only the catalog id is client
/// input. The path comes from the database and is admitted like a download, then parsed with
/// the upload budgets. Errors never include a path.
pub fn prepare_web_rescan(
    conn: &Connection,
    id: i64,
    roots: &[PathBuf],
    limits: WebImportLimits,
) -> Result<PreparedRescan> {
    prepare_web_rescan_with(conn, id, roots, limits, None)
}

/// Metadata the web server got for a STEP file from its isolated reader:
/// dimensions, volume and body count, each optional like on the desktop.
pub type StepMetadata = (Option<[f64; 3]>, Option<f64>, Option<i64>);

/// Reads STEP metadata from an already admitted, opened file. The web server passes a reader
/// that runs OCCT in a separate process; the callback never sees the path.
pub type StepReader<'a> = &'a dyn Fn(&std::fs::File) -> Result<StepMetadata>;

/// [`prepare_web_rescan`] with an optional STEP reader. Without one, STEP stays refused.
pub fn prepare_web_rescan_with(
    conn: &Connection,
    id: i64,
    roots: &[PathBuf],
    limits: WebImportLimits,
    step: Option<StepReader<'_>>,
) -> Result<PreparedRescan> {
    let existing = load(conn, id)?;
    if existing.deleted_at.is_some() {
        return Err(RescanError::NotInCatalog);
    }
    let extension = Path::new(&existing.path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match extension.as_deref() {
        Some("3mf" | "stl" | "obj" | "gcode" | "bgcode") => {}
        Some(e) if is_resin_extension(e) => {}
        Some("stp" | "step") if step.is_some() => {}
        // Reading it without OCCT would silently wipe the dimensions of a good record.
        Some("stp" | "step") => return Err(RescanError::StepUnavailable),
        _ => return Err(RescanError::Unsupported),
    }
    let (file, canonical) = open_below_roots(&existing.path, roots).map_err(|e| match e {
        RescanError::Missing(_) => RescanError::Missing(String::new()),
        other => other,
    })?;
    let stamp = FileStamp::of(&file.metadata().map_err(|_| RescanError::Outside)?);
    // Read through the same admitted handle before the hash pass consumes it, so the
    // metadata and the stamp describe the same file.
    let step_metadata = match step {
        Some(read) if matches!(extension.as_deref(), Some("stp" | "step")) => Some(read(&file)?),
        _ => None,
    };
    let mut new_file =
        read_web_model(file, &canonical, &existing.name, limits).map_err(|kind| {
            match kind.as_str() {
                "resource_limit" => RescanError::TooLarge,
                "changed" => RescanError::Changed,
                "read_failed" => RescanError::Failed("read_failed".into()),
                _ => RescanError::Invalid,
            }
        })?;
    if let Some((dimensions_mm, volume_cm3, object_count)) = step_metadata {
        new_file.dimensions_mm = dimensions_mm;
        new_file.volume_cm3 = volume_cm3;
        new_file.object_count = object_count;
    }
    debug_assert!(matches!(
        new_file.file_type,
        FileType::ThreeMf
            | FileType::Stl
            | FileType::Obj
            | FileType::Gcode
            | FileType::Resin
            | FileType::Stp
    ));
    Ok(PreparedRescan {
        id,
        stored_path: existing.path,
        canonical,
        stamp,
        follow_links: false,
        update: update_from(new_file),
    })
}

/// Short step under the write lock, shared by desktop and web: the entry must still be the same
/// live row with the same path, and the file must still be the one that was parsed. Anything
/// else is `Changed`.
pub fn apply_rescan(conn: &mut Connection, prepared: PreparedRescan) -> Result<ModelFileDto> {
    let current = load(conn, prepared.id)?;
    if current.deleted_at.is_some() || current.path != prepared.stored_path {
        return Err(RescanError::Changed);
    }
    let now = if prepared.follow_links {
        std::fs::metadata(&prepared.canonical)
    } else {
        std::fs::symlink_metadata(&prepared.canonical)
    }
    .map_err(|_| RescanError::Changed)?;
    if !now.is_file() || FileStamp::of(&now) != prepared.stamp {
        return Err(RescanError::Changed);
    }
    store(conn, prepared.id, &prepared.update)
}

/// Step 2 of the web rescan; the same write step as the desktop's.
pub fn apply_web_rescan(conn: &mut Connection, prepared: PreparedRescan) -> Result<ModelFileDto> {
    apply_rescan(conn, prepared)
}

/// Both steps in a row, for callers that do not need the split (tests).
pub fn rescan_file_in_roots(
    conn: &mut Connection,
    id: i64,
    roots: &[PathBuf],
    limits: WebImportLimits,
) -> Result<ModelFileDto> {
    let prepared = prepare_web_rescan(conn, id, roots, limits)?;
    apply_web_rescan(conn, prepared)
}

#[cfg(test)]
#[path = "rescan_tests.rs"]
mod tests;
