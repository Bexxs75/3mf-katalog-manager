//! Parsing and batch persistence shared by transport adapters.
use super::*;
use crate::db::models::{FileType, MaterialRecord};
use crate::read::to_dto;
use crate::{
    obj, stl,
    tagging::{self, TaggingContext},
    threemf,
};
use std::collections::BTreeMap;
use rusqlite::OptionalExtension;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultDto {
    #[serde(skip)]
    pub duplicate_entries: Vec<DuplicateEntry>,
    pub imported: Vec<ModelFileDto>,
    pub duplicate_count: i64,
    /// Individually picked/dropped archives - NOT imported here, but handled by the
    /// frontend through the extract dialog.
    pub pending_archives: Vec<String>,
    /// Files that could not be imported, so the UI can name them.
    pub skipped: Vec<SkippedFileDto>,
}
/// Why a file was left out of an import. The UI shows a translated text per
/// reason; the detailed error only goes to the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    EmptyFolder,
    SourceUnreachable,
    /// The file has 0 bytes.
    Empty,
    /// Not a usable model: damaged, a different format, no geometry, or not readable.
    Invalid,
    /// The catalog could not store it - an app-side error worth a problem report.
    Failed,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFileDto {
    pub path: String,
    pub reason: SkipReason,
}
pub fn is_ignored_import_path(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.starts_with('.') || n.starts_with("~$") || n.to_ascii_lowercase().ends_with(".part")
    })
}
/// Model files: what folder, archive and source-folder runs pick up by themselves, and what counts
/// as "the model" when a archive's companion files are assigned.
pub fn is_model_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_lowercase().as_str(),
                "3mf" | "stl" | "stp" | "step" | "obj"
            )
        })
        .unwrap_or(false)
}
/// Endings of resin slicer output that the catalog stores as `resin`. The list holds sliced files
/// only, formats a printer reads; project files of resin slicers are no print output and stay out.
/// Compared in lower case.
pub const RESIN_EXTENSIONS: &[&str] = &["ctb", "cbddlp", "goo", "pwmx", "pwms", "sl1"];

/// True for an ending (any case, no dot) of a resin slicer file.
pub fn is_resin_extension(extension: &str) -> bool {
    RESIN_EXTENSIONS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(extension))
}

/// Sliced output (G-Code, bgcode, resin files). Catalogable, but never a model: a folder or
/// archive run does not pick these up by itself and an archive's companion files never attach to
/// them. Only files the user names one by one (dialog, drag and drop) are taken in.
pub fn is_sliced_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_lowercase().as_str(), "gcode" | "bgcode") || is_resin_extension(e))
        .unwrap_or(false)
}
/// Everything the catalog can hold: models and sliced output.
pub fn is_catalog_extension(path: &Path) -> bool {
    is_model_extension(path) || is_sliced_extension(path)
}
/// True when the file name carries a real extension that is not a catalog one (`notes.txt`).
/// Names without extension (`README`, `model.`) are not decided here: older catalogs and
/// backups contain them.
pub fn has_foreign_extension(path: &Path) -> bool {
    path.extension().is_some_and(|e| !e.is_empty()) && !is_catalog_extension(path)
}
pub fn compute_content_hash(path: &Path) -> CmdResult<String> {
    // Paths can come from an imported backup: `/dev/zero` would be read forever,
    // a FIFO would block the startup backfill.
    let file = crate::safe_file::open_regular(path).map_err(|e| e.to_string())?;
    compute_reader_hash(file)
}
/// Hash an already checked file descriptor without reopening its path.
pub fn compute_reader_hash(mut reader: impl std::io::Read) -> CmdResult<String> {
    use sha2::{Digest, Sha256};
    const CHUNK_SIZE: usize = 1024 * 1024;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK_SIZE];
    loop {
        let bytes_read = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
pub fn collect_supported_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_symlink()
        || (path.is_dir() && path.file_name().is_some_and(|n| n == ".katalog-papierkorb"))
    {
        return;
    }
    if path.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            collect_supported_files(&entry.path(), out);
        }
    } else if is_model_extension(path) {
        out.push(path.to_path_buf());
    }
}
/// The only place where the STEP preview shows up in the metadata path. On any
/// error the file stays catalogable and just gets no automatic metadata.
#[cfg(feature = "step-preview")]
pub fn step_metadata(path: &Path) -> (Option<[f64; 3]>, Option<f64>, Option<i64>) {
    match crate::step::parse_step_file(path) {
        Ok(doc) => (
            doc.dimensions_mm,
            doc.volume_cm3,
            Some(doc.object_count as i64),
        ),
        Err(err) => {
            log::warn!(target: "step", "metadata not readable ({}): {err}", path.display());
            (None, None, None)
        }
    }
}

#[cfg(not(feature = "step-preview"))]
pub fn step_metadata(_path: &Path) -> (Option<[f64; 3]>, Option<f64>, Option<i64>) {
    (None, None, None)
}

/// A missing or unsupported filesystem timestamp never prevents import.
pub fn disk_modified_at(path: &Path) -> Option<String> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()
        .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339())
}

pub fn read_model_file(path: &Path, display_name: Option<&str>) -> Result<NewFile, String> {
    let file_name = display_name.map(|n| n.to_string()).unwrap_or_else(|| {
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unbenannt")
            .to_string()
    });
    let file_size_bytes = std::fs::metadata(path).map_err(|e| e.to_string())?.len() as i64;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase());

    let mut plate_dimensions_json = None;
    let mut tagging_extent_mm = None;
    let mut print_info = None;
    let (
        file_type,
        dimensions_mm,
        volume_cm3,
        object_count,
        materials,
        metadata,
        thumbnail_png,
        plate_count,
        slice_info_json,
    ) = match extension.as_deref() {
        Some("3mf") => {
            let doc = threemf::parse_3mf_file(path).map_err(|e| e.to_string())?;
            plate_dimensions_json = doc
                .plate_dimensions
                .as_ref()
                .and_then(|p| serde_json::to_string(p).ok());
            tagging_extent_mm = doc.tagging_extent_mm;
            print_info = print_info_record(doc.print_info.as_ref());
            (
                FileType::ThreeMf,
                doc.dimensions_mm,
                doc.volume_cm3,
                Some(doc.object_count as i64),
                doc.materials
                    .into_iter()
                    .map(|m| MaterialRecord {
                        name: m.name,
                        display_color: m.display_color,
                    })
                    .collect::<Vec<_>>(),
                doc.metadata,
                doc.thumbnail_png,
                doc.plate_count.map(|c| c as i64),
                doc.slice_info.and_then(|s| serde_json::to_string(&s).ok()),
            )
        }
        Some("stl") => {
            let doc = stl::parse_stl_file(path).map_err(|e| e.to_string())?;
            (
                FileType::Stl,
                doc.dimensions_mm,
                doc.volume_cm3,
                None,
                Vec::new(),
                BTreeMap::new(),
                None,
                None,
                None,
            )
        }
        Some("stp") | Some("step") => {
            let (dimensions_mm, volume_cm3, object_count) = step_metadata(path);
            (
                FileType::Stp,
                dimensions_mm,
                volume_cm3,
                object_count,
                Vec::new(),
                BTreeMap::new(),
                None,
                None,
                None,
            )
        }
        Some("obj") => {
            let doc = obj::parse_obj_file(path).map_err(|e| e.to_string())?;
            (
                FileType::Obj,
                doc.dimensions_mm,
                doc.volume_cm3,
                None,
                Vec::new(),
                BTreeMap::new(),
                None,
                None,
                None,
            )
        }
        Some("gcode") | Some("bgcode") => {
            // Only the start and the end of the file are read; a file that cannot be read
            // stays catalogued without print data.
            let read = crate::gcode::import_gcode_file(path);
            print_info = read.print_info;
            (
                FileType::Gcode,
                None,
                None,
                None,
                Vec::new(),
                read.metadata,
                read.thumbnail_png,
                read.plate_count,
                read.slice_info_json,
            )
        }
        // Resin files are only catalogued: nothing of their content is read.
        Some(e) if is_resin_extension(e) => (
            FileType::Resin,
            None,
            None,
            None,
            Vec::new(),
            BTreeMap::new(),
            None,
            None,
            None,
        ),
        _ => return Err("nicht unterstütztes Dateiformat".into()),
    };

    let tags = tagging::suggest_tags(&TaggingContext {
        file_name: &file_name,
        dimensions_mm: tagging_extent_mm
            .map(|extent| [extent; 3])
            .or(dimensions_mm),
        object_count,
        materials: &materials,
    });

    let source = crate::threemf::source::detect_source(&metadata);
    Ok(NewFile {
        name: file_name,
        path: path.to_string_lossy().to_string(),
        file_type,
        folder_id: None,
        origin: "local".to_string(),
        cloud_id: None,
        sync_status: "local-only".to_string(),
        file_size_bytes,
        dimensions_mm,
        volume_cm3,
        object_count,
        thumbnail_png,
        imported_at: chrono::Utc::now().to_rfc3339(),
        file_modified_at: disk_modified_at(path),
        materials,
        metadata: metadata.clone(),
        tags,
        print_status: "not_printed".to_string(),
        last_viewed_at: None,
        creator: metadata.get("Designer").cloned(),
        content_hash: None,
        render_snapshot_png: None,
        custom_image_png: None,
        source_url: crate::threemf::source::derive_source_url(&source),
        license: None,
        source,
        queue_position: None,
        favorite: false,
        plate_count,
        slice_info_json,
        plate_dimensions_json,
        print_info,
    })
}

/// The print data of a read 3MF as the record the catalog stores (stamped with the read time).
fn print_info_record(
    info: Option<&threemf::print_info::PrintInfo>,
) -> Option<crate::db::models::PrintInfoRecord> {
    info.map(|info| {
        crate::db::models::PrintInfoRecord::from_print_info(info, chrono::Utc::now().to_rfc3339())
    })
}

/// Web import defaults and the largest values the server accepts (`KATALOG_IMPORT_MAX_*`).
/// Measured with the release build of `read_web_model`: about 70 MB of peak RAM per million
/// triangles (5.7 M triangles: 383 MB, 4.1 s). Imports run one job at a time, so the peak
/// is roughly one parser; the absolute caps stay far below the parser's own 40 M / 60 M.
pub const WEB_DEFAULT_MAX_VERTICES: usize = 6_000_000;
pub const WEB_DEFAULT_MAX_TRIANGLES: usize = 8_000_000;
pub const WEB_ABSOLUTE_MAX_VERTICES: usize = 15_000_000;
pub const WEB_ABSOLUTE_MAX_TRIANGLES: usize = 20_000_000;

/// Explicit web budgets; desktop parser defaults are unaffected.
#[derive(Debug, Clone, Copy)]
pub struct WebImportLimits {
    pub max_file_bytes: u64,
    /// Hard-clamped to 512 MiB by the reader; uploads should enforce the same cap.
    pub max_mesh_file_bytes: u64,
    /// Hard-clamped to 1 GiB; includes every ZIP entry, even unused resources.
    pub max_unpacked_bytes: u64,
    /// Aggregate retained mesh budget across all referenced 3MF model entries.
    pub max_vertices: usize,
    pub max_triangles: usize,
}

impl Default for WebImportLimits {
    fn default() -> Self {
        Self { max_file_bytes: 1024 * 1024 * 1024, max_mesh_file_bytes: 512 * 1024 * 1024,
            max_unpacked_bytes: 1024 * 1024 * 1024, max_vertices: WEB_DEFAULT_MAX_VERTICES, max_triangles: WEB_DEFAULT_MAX_TRIANGLES }
    }
}

/// The stable reason kind is all the client gets; the parser's own message goes to the log so a
/// rejected upload can still be diagnosed.
fn log_web_parse_failure(name: &str, error: &dyn std::fmt::Display) {
    log::warn!(target: "import", "could not read \"{name}\": {error}");
}

/// Parse only the supplied descriptor. `path` is a logical DB path, never opened.
/// The caller verifies O_NOFOLLOW, journal identity and link count before calling.
/// Errors are stable kinds and contain no filesystem paths or parser input.
pub fn read_web_model(
    mut file: std::fs::File,
    path: &Path,
    name: &str,
    limits: WebImportLimits,
) -> Result<NewFile, String> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Seek, SeekFrom};
    let stat = file.metadata().map_err(|_| "read_failed")?;
    if !stat.is_file() || stat.len() == 0 {
        return Err("invalid".into());
    }
    let is_mesh = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("obj") || s.eq_ignore_ascii_case("stl"));
    let max_bytes = if is_mesh {
        limits
            .max_file_bytes
            .min(limits.max_mesh_file_bytes)
            .min(512 * 1024 * 1024)
    } else {
        limits.max_file_bytes
    };
    if stat.len() > max_bytes {
        return Err("resource_limit".into());
    }
    file.seek(SeekFrom::Start(0)).map_err(|_| "read_failed")?;
    let mut hasher = Sha256::new();
    let mut count = 0u64;
    let mut buffer = [0u8; 65536];
    loop {
        let n = file.read(&mut buffer).map_err(|_| "read_failed")?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > max_bytes {
            return Err("resource_limit".into());
        }
        hasher.update(&buffer[..n]);
    }
    if count != stat.len() {
        return Err("changed".into());
    }
    let hash = format!("{:x}", hasher.finalize());
    file.seek(SeekFrom::Start(0)).map_err(|_| "read_failed")?;
    let mut bytes = Vec::new();
    if is_mesh {
        (&mut file)
            .take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| "read_failed")?;
        if bytes.len() as u64 != count || format!("{:x}", Sha256::digest(&bytes)) != hash {
            return Err("changed".into());
        }
    }
    let display_name = Some(name);
    let file_name = display_name.map(|n| n.to_string()).unwrap_or_else(|| {
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unbenannt")
            .to_string()
    });
    let file_size_bytes = stat.len() as i64;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase());

    let mut plate_dimensions_json = None;
    let mut tagging_extent_mm = None;
    let mut print_info = None;
    let (
        file_type,
        dimensions_mm,
        volume_cm3,
        object_count,
        materials,
        metadata,
        thumbnail_png,
        plate_count,
        slice_info_json,
    ) = match extension.as_deref() {
        Some("3mf") => {
            use threemf::ThreeMfError as E;
            let classify = |e: E| {
                log_web_parse_failure(name, &e);
                match e {
                    E::ResourceLimitExceeded(_) | E::EntryTooLarge { .. } | E::MaxDepthExceeded => {
                        "resource_limit"
                    }
                    _ => "invalid",
                }
            };
            match threemf::parse_web_reader(
                &mut file,
                WebImportLimits {
                    max_unpacked_bytes: limits.max_unpacked_bytes.min(1024 * 1024 * 1024),
                    ..limits
                },
            ) {
                Err(E::UnpackedLimit(_) | E::VertexLimit(_) | E::TriangleLimit(_)) => {
                    let info =
                        threemf::container::read_web_metadata(&mut file).map_err(classify)?;
                    print_info = print_info_record(Some(&info.print_info));
                    (
                        FileType::ThreeMf,
                        None,
                        None,
                        None,
                        Vec::new(),
                        BTreeMap::new(),
                        info.thumbnail,
                        info.plate_count.map(i64::from),
                        info.slice_info.and_then(|s| serde_json::to_string(&s).ok()),
                    )
                }
                Err(e) => return Err(classify(e).into()),
                Ok(doc) => {
                    plate_dimensions_json = doc
                        .plate_dimensions
                        .as_ref()
                        .and_then(|p| serde_json::to_string(p).ok());
                    tagging_extent_mm = doc.tagging_extent_mm;
                    print_info = print_info_record(doc.print_info.as_ref());
                    (
                        FileType::ThreeMf,
                        doc.dimensions_mm,
                        doc.volume_cm3,
                        Some(doc.object_count as i64),
                        doc.materials
                            .into_iter()
                            .map(|m| MaterialRecord {
                                name: m.name,
                                display_color: m.display_color,
                            })
                            .collect::<Vec<_>>(),
                        doc.metadata,
                        doc.thumbnail_png,
                        doc.plate_count.map(|c| c as i64),
                        doc.slice_info.and_then(|s| serde_json::to_string(&s).ok()),
                    )
                }
            }
        }
        Some("stl") => {
            let doc =
                stl::parse_stl_bytes_limited(&bytes, limits.max_vertices, limits.max_triangles)
                    .map_err(|e| {
                        log_web_parse_failure(name, &e);
                        if matches!(e, stl::StlError::TooLarge) {
                            "resource_limit"
                        } else {
                            "invalid"
                        }
                    })?;
            (
                FileType::Stl,
                doc.dimensions_mm,
                doc.volume_cm3,
                None,
                Vec::new(),
                BTreeMap::new(),
                None,
                None,
                None,
            )
        }
        Some("stp") | Some("step") => {
            let (dimensions_mm, volume_cm3, object_count) = (None, None, None);
            (
                FileType::Stp,
                dimensions_mm,
                volume_cm3,
                object_count,
                Vec::new(),
                BTreeMap::new(),
                None,
                None,
                None,
            )
        }
        Some("obj") => {
            let doc = obj::parse_obj_bytes_limited(
                &bytes,
                limits.max_vertices,
                Some(limits.max_triangles as u64),
            )
            .map_err(|e| {
                log_web_parse_failure(name, &e);
                if matches!(e, obj::ObjError::TooLarge) {
                    "resource_limit"
                } else {
                    "invalid"
                }
            })?;
            (
                FileType::Obj,
                doc.dimensions_mm,
                doc.volume_cm3,
                None,
                Vec::new(),
                BTreeMap::new(),
                None,
                None,
                None,
            )
        }
        Some("gcode") | Some("bgcode") => {
            file.seek(SeekFrom::Start(0)).map_err(|_| "read_failed")?;
            let read = crate::gcode::import_gcode(&mut file);
            print_info = read.print_info;
            (
                FileType::Gcode,
                None,
                None,
                None,
                Vec::new(),
                read.metadata,
                read.thumbnail_png,
                read.plate_count,
                read.slice_info_json,
            )
        }
        // Resin files are only catalogued: nothing of their content is read.
        Some(e) if is_resin_extension(e) => (
            FileType::Resin,
            None,
            None,
            None,
            Vec::new(),
            BTreeMap::new(),
            None,
            None,
            None,
        ),
        _ => return Err("unsupported".into()),
    };

    // Detect in-place replacement while seeking through a ZIP or STEP descriptor.
    if !is_mesh {
        file.seek(SeekFrom::Start(0)).map_err(|_| "read_failed")?;
        let mut final_hasher = Sha256::new();
        let mut final_count = 0u64;
        loop {
            let n = file.read(&mut buffer).map_err(|_| "read_failed")?;
            if n == 0 {
                break;
            }
            final_count += n as u64;
            if final_count > max_bytes {
                return Err("resource_limit".into());
            }
            final_hasher.update(&buffer[..n]);
        }
        if final_count != count || format!("{:x}", final_hasher.finalize()) != hash {
            return Err("changed".into());
        }
    }

    let tags = tagging::suggest_tags(&TaggingContext {
        file_name: &file_name,
        dimensions_mm: tagging_extent_mm
            .map(|extent| [extent; 3])
            .or(dimensions_mm),
        object_count,
        materials: &materials,
    });

    let source = crate::threemf::source::detect_source(&metadata);
    Ok(NewFile {
        name: file_name,
        path: path.to_string_lossy().to_string(),
        file_type,
        folder_id: None,
        origin: "local".to_string(),
        cloud_id: None,
        sync_status: "local-only".to_string(),
        file_size_bytes,
        dimensions_mm,
        volume_cm3,
        object_count,
        thumbnail_png,
        imported_at: chrono::Utc::now().to_rfc3339(),
        file_modified_at: stat
            .modified()
            .ok()
            .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339()),
        materials,
        metadata: metadata.clone(),
        tags,
        print_status: "not_printed".to_string(),
        last_viewed_at: None,
        creator: metadata.get("Designer").cloned(),
        content_hash: Some(hash),
        render_snapshot_png: None,
        custom_image_png: None,
        source_url: crate::threemf::source::derive_source_url(&source),
        license: None,
        source,
        queue_position: None,
        favorite: false,
        plate_count,
        slice_info_json,
        plate_dimensions_json,
        print_info,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    Batched,
    Atomic,
}

/// Files stored per transaction. SQLite fsyncs on every commit, so one commit
/// per file would be slow; one commit for the whole import would hold the lock
/// for minutes.
pub const IMPORT_BATCH_SIZE: usize = 25;

/// How a batch import reaches the database. With the app's shared connection
/// every call locks it only for its own duration: the UI thread keeps
/// answering while files are read (a synchronous command waiting for the lock
/// freezes the window).
pub trait ImportDb {
    /// Hash outside the connection lock; adapters may report I/O diagnostics.
    fn hash(&mut self, path: &Path) -> CmdResult<String> {
        compute_content_hash(path)
    }
    fn batch_options(&self) -> BatchOptions {
        BatchOptions::default()
    }
    fn read_file(&mut self, path: &Path) -> CmdResult<NewFile> {
        read_model_file(path, None).map_err(Into::into)
    }
    fn report_in_flight(&self, _count: usize) {}
    fn savepoint_control(&self) -> fn(&Connection, &str) -> rusqlite::Result<()> {
        |conn, sql| conn.execute_batch(sql)
    }
    fn with_conn<R>(&mut self, f: impl FnOnce(&mut Connection) -> CmdResult<R>) -> CmdResult<R>;
}
impl ImportDb for &Mutex<Connection> {
    fn with_conn<R>(&mut self, f: impl FnOnce(&mut Connection) -> CmdResult<R>) -> CmdResult<R> {
        let mut conn = self
            .lock()
            .map_err(|_| "database lock poisoned".to_string())?;
        f(&mut conn)
    }
}
impl ImportDb for &mut Connection {
    fn with_conn<R>(&mut self, f: impl FnOnce(&mut Connection) -> CmdResult<R>) -> CmdResult<R> {
        f(self)
    }
}

/// A parsed file waiting to be stored with the next batch.
pub struct PendingImport {
    pub path: PathBuf,
    /// Set for folder imports: the root the file's subfolders are mirrored from.
    pub folder_root: Option<PathBuf>,
    pub new_file: NewFile,
}

#[cfg(any(test, feature = "test-support"))]
pub fn import_many_in_batches(
    db: &mut impl ImportDb,
    roots: Vec<PathBuf>,
    mode: ImportMode,
) -> CmdResult<ImportResultDto> {
    import_many_controlled(db, roots, mode, None)
}
#[cfg(any(test, feature = "test-support"))]
pub fn import_many_controlled(
    db: &mut impl ImportDb,
    roots: Vec<PathBuf>,
    mode: ImportMode,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> CmdResult<ImportResultDto> {
    import_many_selected(db, roots, mode, cancel, None)
}
pub fn import_many_selected(
    db: &mut impl ImportDb,
    roots: Vec<PathBuf>,
    mode: ImportMode,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    selected: Option<&[PathBuf]>,
) -> CmdResult<ImportResultDto> {
    let mut seen_paths = HashSet::new();
    let mut result = ImportResultDto {
        duplicate_entries: Vec::new(),
        imported: Vec::new(),
        duplicate_count: 0,
        // Archives aren't known here: they're split off and attached by the
        // desktop compatibility callers once
        // `import_many`/`import_many_with_conn` has returned.
        pending_archives: Vec::new(),
        skipped: Vec::new(),
    };
    let mut batch = Vec::with_capacity(IMPORT_BATCH_SIZE);

    let key =
        |path: &Path| crate::disk_sync::path_key(path, crate::disk_sync::CASE_INSENSITIVE_PATHS);
    let mut remaining = selected.map(|paths| {
        paths
            .iter()
            .map(|p| (key(p), p.clone()))
            .collect::<std::collections::HashMap<_, _>>()
    });
    for root in roots {
        let folder_root = root.is_dir().then(|| root.clone());
        let mut candidates = Vec::new();
        collect_supported_files(&root, &mut candidates);

        for candidate in candidates {
            let path = if let Some(paths) = &mut remaining {
                let Some(selected_path) = paths.remove(&key(&candidate)) else {
                    continue;
                };
                selected_path
            } else {
                candidate
            };
            if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                return Err(CmdError::expected("cancelled"));
            }
            let path_str = path.to_string_lossy().to_string();
            if !seen_paths.insert(path_str.clone()) {
                continue;
            }
            if mode != ImportMode::Atomic {
                match db.with_conn(|conn| {
                    db::find_existing_by_path(conn, &path_str).map_err(|e| e.to_string().into())
                }) {
                    Ok(found) if !found.is_empty() => {
                        result.duplicate_count += 1;
                        result.duplicate_entries.push(DuplicateEntry::new(
                            path_str.clone(),
                            "path",
                            &found,
                        ));
                        continue;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        log::error!(target: "import", "duplicate check failed: {e}");
                        result.skip(path_str, SkipReason::Failed);
                        continue;
                    }
                }
            }
            if std::fs::metadata(&path).is_ok_and(|m| m.len() == 0) {
                log::debug!(target: "import", "übersprungen (leere Datei): {path_str}");
                result.skip(path_str, SkipReason::Empty);
                continue;
            }

            let content_hash = match db.hash(&path) {
                Ok(h) => h,
                // The host hash adapter owns fault diagnostics; retain the same
                // per-file outcome regardless of its logging policy.
                Err(e) => {
                    log::debug!(target: "import", "übersprungen (Hashing fehlgeschlagen): {path_str}: {e}");
                    result.skip(path_str, SkipReason::Invalid);
                    continue;
                }
            };
            if mode != ImportMode::Atomic {
                match db.with_conn(|conn| {
                    db::find_existing_by_hash(conn, &content_hash).map_err(|e| e.to_string().into())
                }) {
                    Ok(found) if !found.is_empty() => {
                        result.duplicate_count += 1;
                        result.duplicate_entries.push(DuplicateEntry::new(
                            path_str.clone(),
                            "hash",
                            &found,
                        ));
                        continue;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        log::error!(target: "import", "duplicate check (hash) failed: {e}");
                        result.skip(path_str, SkipReason::Failed);
                        continue;
                    }
                }
            }
            let mut new_file = match db.read_file(&path) {
                Ok(f) => f,
                Err(e) => {
                    log::debug!(target: "import", "übersprungen: {path_str}: {e}");
                    result.skip(path_str, SkipReason::Invalid);
                    continue;
                }
            };
            new_file.content_hash = Some(content_hash);
            batch.push(PendingImport {
                path,
                folder_root: folder_root.clone(),
                new_file,
            });
            db.report_in_flight(batch.len());
            if mode == ImportMode::Batched && batch.len() >= IMPORT_BATCH_SIZE {
                store_batch(db, &mut batch, &mut result, mode)?;
            }
        }
        if let Some(paths) = &mut remaining {
            let root_key = key(&root);
            paths.retain(|path_key, path| {
                if !path_key.starts_with(&root_key) {
                    return true;
                }
                if is_model_extension(path) && path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
                    log::error!(target: "import", "selected model missing from directory walk: {}", path.display());
                    result.skip(path.to_string_lossy().into_owned(), SkipReason::Failed);
                }
                false
            });
        }
    }
    if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
        return Err(CmdError::expected("cancelled"));
    }
    if mode == ImportMode::Atomic {
        let (local, _) = store_transaction_controlled(db, &mut batch, mode, cancel);
        merge_import_result(&mut result, local?.0);
    } else {
        store_batch(db, &mut batch, &mut result, mode)?;
    }
    Ok(result)
}

impl ImportResultDto {
    fn skip(&mut self, path: String, reason: SkipReason) {
        self.skipped.push(SkippedFileDto { path, reason });
    }
}

/// Stores the pending files in one transaction and empties `batch`.
pub fn store_batch(
    db: &mut impl ImportDb,
    batch: &mut Vec<PendingImport>,
    result: &mut ImportResultDto,
    mode: ImportMode,
) -> CmdResult<()> {
    store_batch_detailed(db, batch, result, mode, &mut Vec::new())
}
pub fn store_batch_detailed(
    db: &mut impl ImportDb,
    batch: &mut Vec<PendingImport>,
    result: &mut ImportResultDto,
    mode: ImportMode,
    duplicates: &mut Vec<DuplicateEntry>,
) -> CmdResult<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let (attempt, commit_failed) = store_transaction(db, batch, mode);
    match attempt {
        Ok((local, committed_duplicates)) => {
            merge_import_result(result, local);
            duplicates.extend(committed_duplicates);
        }
        Err(_) if commit_failed && mode == ImportMode::Batched => {
            for pending in batch.iter_mut() {
                let (single, single_commit_failed) =
                    store_transaction(db, std::slice::from_mut(pending), mode);
                match single {
                    Ok((local, committed_duplicates)) => {
                        merge_import_result(result, local);
                        duplicates.extend(committed_duplicates);
                    }
                    Err(error) if single_commit_failed && error.expected => result.skip(
                        pending.path.to_string_lossy().into_owned(),
                        SkipReason::Failed,
                    ),
                    Err(error) => return Err(error),
                }
            }
        }
        Err(error) => return Err(error),
    }
    batch.clear();
    Ok(())
}

pub fn empty_import_result() -> ImportResultDto {
    ImportResultDto {
        duplicate_entries: Vec::new(),
        imported: Vec::new(),
        duplicate_count: 0,
        pending_archives: Vec::new(),
        skipped: Vec::new(),
    }
}
fn merge_import_result(result: &mut ImportResultDto, local: ImportResultDto) {
    result.imported.extend(local.imported);
    result.skipped.extend(local.skipped);
    result.duplicate_count += local.duplicate_count;
    result.duplicate_entries.extend(local.duplicate_entries);
}
fn database_error(error: impl std::fmt::Display) -> CmdError {
    format!("database: {error}").into()
}
fn file_statement_error(error: &DbError) -> bool {
    matches!(error, DbError::Invalid(_))
        || matches!(error,
        DbError::Sqlite(rusqlite::Error::SqliteFailure(code, _))
        if code.code == rusqlite::ErrorCode::ConstraintViolation)
}
/// Only committed results escape this function. Keeping the inputs borrowed
/// lets the caller recover a failed commit without re-reading the files.
fn store_transaction(
    db: &mut impl ImportDb,
    pending: &mut [PendingImport],
    mode: ImportMode,
) -> (CmdResult<(ImportResultDto, Vec<DuplicateEntry>)>, bool) {
    store_transaction_controlled(db, pending, mode, None)
}
fn store_transaction_controlled(
    db: &mut impl ImportDb,
    pending: &mut [PendingImport],
    mode: ImportMode,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> (CmdResult<(ImportResultDto, Vec<DuplicateEntry>)>, bool) {
    let control = db.savepoint_control();
    let options = db.batch_options();
    let mut commit_failed = false;
    let result = db.with_conn(|conn| {
        let mut local = empty_import_result();
        let mut duplicates = Vec::new();
        let tx = conn.transaction_with_behavior(options.transaction).map_err(database_error)?;
        if let Some(folder) = &options.fixed_folder {
            let valid = db::list_folders(&tx).map_err(database_error)?.iter().any(|row|
                row.id == folder.id && Path::new(&row.path) == folder.root);
            if !valid { return Err(CmdError::expected("targetMissing")); }
        }
        for item in pending {
            // A model that was only removed from the catalog (no trash copy, its file stayed on disk)
            // and is added again comes back with everything it had instead of counting as a duplicate.
            // Only for the same content, proven by two present, equal hashes: a row without a hash (an old
            // catalog or backup) or a file that could not be hashed stays a path duplicate as before.
            let removed_row: Option<i64> = tx.query_row(
                "SELECT id FROM files WHERE path = ?1 AND deleted_at IS NOT NULL AND trash_path IS NULL
                 AND content_hash = ?2",
                rusqlite::params![&item.new_file.path, &item.new_file.content_hash], |row| row.get(0)).optional().map_err(database_error)?;
            if let Some(id) = removed_row {
                control(&tx, "SAVEPOINT import_file").map_err(database_error)?;
                let restored: Result<ModelFileDto, DbError> = (|| {
                    db::restore_file(&tx, id, None)?;
                    // A model that a folder removal took out of the catalog keeps a mark; it is only cleared once
                    // its folder rows are back (rebuilt from the remembered root like a restore), or once the
                    // caller named the folder explicitly or imported below a root of its own.
                    let from_folder_removal: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM folder_trash_origin WHERE file_id = ?1)", [id], |r| r.get(0))?;
                    let folder_id = if let Some(folder) = &options.fixed_folder { Some(folder.id) } else { match item.folder_root.as_deref().zip(item.path.parent()) {
                        Some((root, dir)) => {
                            let root_is_new = !db::folder_path_exists(&tx, root)?;
                            let folder = db::ensure_folder_path(&tx, root, dir)?;
                            if root_is_new { db::attach_folder_to_parent_by_path(&tx, root)?; }
                            Some(folder)
                        }
                        None => None,
                    }};
                    if let Some(folder_id) = folder_id {
                        tx.execute("UPDATE files SET folder_id = ?1 WHERE id = ?2", rusqlite::params![folder_id, id])?;
                        tx.execute("DELETE FROM folder_trash_origin WHERE file_id = ?1", [id])?;
                        crate::catalog_removal::clear_folder_removal_root(&tx, id)?;
                    } else if from_folder_removal {
                        crate::model_trash::rebuild_folders_after_removal(&tx, id, Path::new(&item.new_file.path))?;
                    }
                    let file = db::get_file(&tx, id)?.ok_or_else(|| DbError::Other("restored file missing".into()))?;
                    let spools = db::list_filament_spools_with_images(&tx, options.fixed_folder.is_none())?;
                    Ok(to_dto(file, &spools))
                })();
                match restored {
                    Ok(dto) => {
                        control(&tx, "RELEASE import_file").map_err(database_error)?;
                        local.imported.push(dto);
                    }
                    Err(error) => {
                        control(&tx, "ROLLBACK TO import_file; RELEASE import_file").map_err(database_error)?;
                        if mode == ImportMode::Atomic || !file_statement_error(&error) { return Err(database_error(error)); }
                        local.skip(item.path.to_string_lossy().into_owned(), SkipReason::Failed);
                    }
                }
                continue;
            }
            if tx.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE path = ?1)", [&item.new_file.path], |row| row.get::<_, bool>(0)).map_err(database_error)? {
                local.duplicate_count += 1;
                // The row may be soft-deleted (still blocks the unique path); the live-only lookup then yields no name.
                let found = db::find_existing_by_path(&tx, &item.new_file.path).map_err(database_error)?;
                duplicates.push(DuplicateEntry::new(item.new_file.path.clone(), "path", &found));
                continue;
            }
            if let Some(hash) = &item.new_file.content_hash {
                let found = db::find_existing_by_hash(&tx, hash).map_err(database_error)?;
                if !found.is_empty() {
                    local.duplicate_count += 1;
                    duplicates.push(DuplicateEntry::new(item.new_file.path.clone(), "hash", &found));
                    continue;
                }
            }
            control(&tx, "SAVEPOINT import_file").map_err(database_error)?;
            let stored: Result<ModelFileDto, DbError> = (|| {
                item.new_file.folder_id = if let Some(folder) = &options.fixed_folder { Some(folder.id) } else { match item.folder_root.as_deref().zip(item.path.parent()) {
                    Some((root, dir)) => {
                        // `ensure_folder_path` creates the import root without a parent. A root that
                        // is new here is hung below its catalogued parent folder, as the archive
                        // import does; a root that already exists keeps its place in the tree.
                        let root_is_new = !db::folder_path_exists(&tx, root)?;
                        let id = db::ensure_folder_path(&tx, root, dir)?;
                        if root_is_new {
                            db::attach_folder_to_parent_by_path(&tx, root)?;
                        }
                        Some(id)
                    }
                    None => None,
                }};
                let id = db::insert_file_within_tx(&tx, &item.new_file)?;
                let file = db::get_file(&tx, id)?.ok_or_else(|| DbError::Other("imported file missing".into()))?;
                let spools = db::list_filament_spools_with_images(&tx, options.fixed_folder.is_none())?;
                Ok(to_dto(file, &spools))
            })();
            match stored {
                Ok(dto) => {
                    control(&tx, "RELEASE import_file").map_err(database_error)?;
                    local.imported.push(dto);
                }
                Err(error) => {
                    control(&tx, "ROLLBACK TO import_file; RELEASE import_file").map_err(database_error)?;
                    if mode == ImportMode::Atomic || !file_statement_error(&error) { return Err(database_error(error)); }
                    local.skip(item.path.to_string_lossy().into_owned(), SkipReason::Failed);
                }
            }
        }
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) { return Err(CmdError::expected("cancelled")); }
        if let Err(error) = tx.commit() {
            // rusqlite rolls back on Drop after a rejected COMMIT. Never retry
            // unless the connection confirms that transaction has ended.
            if !conn.is_autocommit() {
                conn.execute_batch("ROLLBACK").map_err(database_error)?;
            }
            commit_failed = true;
            let file_related = matches!(&error, rusqlite::Error::SqliteFailure(code, _) if code.code == rusqlite::ErrorCode::ConstraintViolation);
            return Err(if file_related { CmdError::expected(format!("database: {error}")) } else { database_error(error) });
        }
        local.duplicate_entries = duplicates.clone();
        Ok((local, duplicates))
    });
    (result, commit_failed)
}

/// Applies per-job transaction/assignment options without retaining a connection lock.
pub(crate) struct ConfiguredDb<'a, D> {
    pub db: &'a mut D,
    pub options: BatchOptions,
}
impl<D: ImportDb> ImportDb for ConfiguredDb<'_, D> {
    fn batch_options(&self) -> BatchOptions {
        self.options.clone()
    }
    fn with_conn<R>(&mut self, f: impl FnOnce(&mut Connection) -> CmdResult<R>) -> CmdResult<R> {
        self.db.with_conn(f)
    }
    fn savepoint_control(&self) -> fn(&Connection, &str) -> rusqlite::Result<()> {
        self.db.savepoint_control()
    }
}

#[cfg(test)]
#[path = "import_batch_tests.rs"]
mod import_batch_tests;

#[cfg(test)]
#[path = "print_info_import_tests.rs"]
mod print_info_import_tests;

#[cfg(test)]
mod web_reader_tests {
    use super::*;
    use std::io::Write;

    fn fixture(bytes: &[u8]) -> std::fs::File {
        // The clock can be too coarse (macOS) for parallel tests: add a counter.
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "web-reader-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(path).unwrap();
        file.write_all(bytes).unwrap();
        file
    }

    #[test]
    fn web_reader_uses_handle_not_logical_path_and_hashes_same_bytes() {
        use sha2::{Digest, Sha256};
        let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        let doc = read_web_model(
            fixture(bytes),
            Path::new("/does/not/exist.obj"),
            "triangle.obj",
            WebImportLimits::default(),
        )
        .unwrap();
        assert_eq!(
            doc.content_hash,
            Some(format!("{:x}", Sha256::digest(bytes)))
        );
        assert_eq!(doc.name, "triangle.obj");
        assert!(doc.dimensions_mm.is_some());
    }

    #[test]
    fn web_reader_rejects_small_byte_and_vertex_budgets() {
        let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        for limits in [
            WebImportLimits {
                max_mesh_file_bytes: 8,
                ..WebImportLimits::default()
            },
            WebImportLimits {
                max_vertices: 2,
                ..WebImportLimits::default()
            },
            WebImportLimits {
                max_triangles: 0,
                ..WebImportLimits::default()
            },
        ] {
            assert!(read_web_model(fixture(bytes), Path::new("x.obj"), "x.obj", limits).is_err());
        }
    }
    #[test]
    fn web_reader_bounds_stl_and_zip_unpack_and_mesh() {
        let stl = b"solid x\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendsolid x\n";
        assert!(read_web_model(
            fixture(stl),
            Path::new("x.stl"),
            "x.stl",
            WebImportLimits {
                max_vertices: 2,
                ..WebImportLimits::default()
            }
        )
        .is_err());
        let xml = br#"<model unit="millimeter"><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml).unwrap();
        zip.start_file(
            "Metadata/thumbnail.png",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"picture").unwrap();
        zip.start_file(
            "Metadata/model_settings.config",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"<config><plate></plate></config>").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(read_web_model(
            fixture(&bytes),
            Path::new("x.3mf"),
            "x.3mf",
            WebImportLimits::default()
        )
        .is_ok());
        for limits in [
            WebImportLimits {
                max_unpacked_bytes: 10,
                ..WebImportLimits::default()
            },
            WebImportLimits {
                max_vertices: 2,
                ..WebImportLimits::default()
            },
            WebImportLimits {
                max_triangles: 0,
                ..WebImportLimits::default()
            },
        ] {
            let file =
                read_web_model(fixture(&bytes), Path::new("x.3mf"), "x.3mf", limits).unwrap();
            assert_eq!(file.thumbnail_png.as_deref(), Some(&b"picture"[..]));
            assert_eq!(file.plate_count, Some(1));
            assert_eq!(file.file_size_bytes, bytes.len() as i64);
            assert!(file.content_hash.is_some());
            assert_eq!(file.dimensions_mm, None);
            assert_eq!(file.volume_cm3, None);
            assert_eq!(file.object_count, None);
        }
    }
    #[test]
    fn web_reader_names_a_limit_but_not_a_broken_package() {
        let package = |entries: &[(&str, &[u8])]| {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (name, data) in entries {
                zip.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        let xml: &[u8] = br#"<model unit="millimeter"><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#;
        let good = package(&[("3D/3dmodel.model", xml)]);
        let limited = WebImportLimits {
            max_triangles: 0,
            ..WebImportLimits::default()
        };
        let file = read_web_model(fixture(&good), Path::new("x.3mf"), "x.3mf", limited).unwrap();
        assert_eq!(file.thumbnail_png, None);
        assert_eq!(file.object_count, None);
        let tiny = WebImportLimits {
            max_unpacked_bytes: 10,
            ..limited
        };
        let missing = package(&[("other.model", xml)]);
        assert_eq!(
            read_web_model(fixture(&missing), Path::new("x.3mf"), "x.3mf", tiny)
                .err()
                .as_deref(),
            Some("invalid")
        );
        let small = WebImportLimits {
            max_file_bytes: 10,
            ..tiny
        };
        assert_eq!(
            read_web_model(fixture(&good), Path::new("x.3mf"), "x.3mf", small)
                .err()
                .as_deref(),
            Some("resource_limit")
        );
        let mut too_many = good.clone();
        let end = too_many.len() - 22;
        too_many[end + 10..end + 12].copy_from_slice(&10_001u16.to_le_bytes());
        assert_eq!(
            read_web_model(fixture(&too_many), Path::new("x.3mf"), "x.3mf", tiny)
                .err()
                .as_deref(),
            Some("resource_limit")
        );
        let broken = b"this is not a zip archive".to_vec();
        assert_eq!(
            read_web_model(
                fixture(&broken),
                Path::new("x.3mf"),
                "x.3mf",
                WebImportLimits::default()
            )
            .err()
            .as_deref(),
            Some("invalid")
        );
    }
    /// 3MF with three vertices and `count` triangles (indexed, like a Bambu export).
    fn many_triangle_3mf(count: usize) -> std::fs::File {
        let mut xml = String::with_capacity(count * 36 + 400);
        xml.push_str(r#"<model unit="millimeter"><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles>"#);
        for _ in 0..count { xml.push_str(r#"<triangle v1="0" v2="1" v3="2"/>"#); }
        xml.push_str(r#"</triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#);
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        fixture(&zip.finish().unwrap().into_inner())
    }
    /// 0.20.0: a model with 3.5 million triangles passes the web defaults (they were 3 million);
    /// the old limit yields metadata only. An oversized STL is still rejected.
    #[test]
    fn web_defaults_accept_3_5_million_triangles_and_still_reject_above_the_limit() {
        let old = WebImportLimits { max_vertices: 2_000_000, max_triangles: 3_000_000, ..WebImportLimits::default() };
        assert_eq!(read_web_model(many_triangle_3mf(3_500_000), Path::new("x.3mf"), "x.3mf", old).unwrap().object_count, None);
        let accepted = read_web_model(many_triangle_3mf(3_500_000), Path::new("x.3mf"), "x.3mf", WebImportLimits::default());
        assert_eq!(accepted.unwrap().object_count, Some(1));
        // Above the new default: a binary STL header with 8 000 001 triangles (sparse file, no memory).
        let mut stl = fixture(&[0u8; 80]);
        let over = WEB_DEFAULT_MAX_TRIANGLES as u32 + 1;
        stl.write_all(&over.to_le_bytes()).unwrap();
        stl.set_len(84 + 50 * u64::from(over)).unwrap();
        assert_eq!(read_web_model(stl, Path::new("x.stl"), "x.stl", WebImportLimits::default()).err().as_deref(), Some("resource_limit"));
    }
    #[test]
    fn web_reader_names_stl_and_nesting_limits_but_not_broken_geometry() {
        let stl = b"solid x\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendsolid x\n";
        let tight = WebImportLimits {
            max_triangles: 0,
            ..WebImportLimits::default()
        };
        assert_eq!(
            read_web_model(fixture(stl), Path::new("x.stl"), "x.stl", tight)
                .err()
                .as_deref(),
            Some("resource_limit")
        );
        let mut binary = vec![0u8; 80];
        binary.extend_from_slice(&2u32.to_le_bytes());
        binary.extend_from_slice(&[0u8; 100]);
        let one = WebImportLimits {
            max_triangles: 1,
            ..WebImportLimits::default()
        };
        assert_eq!(
            read_web_model(fixture(&binary), Path::new("x.stl"), "x.stl", one)
                .err()
                .as_deref(),
            Some("resource_limit")
        );
        assert_eq!(
            read_web_model(
                fixture(b"solid x\nendsolid x\n"),
                Path::new("x.stl"),
                "x.stl",
                WebImportLimits::default()
            )
            .err()
            .as_deref(),
            Some("invalid")
        );

        let package = |xml: String| {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap().into_inner()
        };
        let wrap = |resources: String| {
            format!(
                r#"<model unit="millimeter"><resources>{resources}</resources><build><item objectid="1"/></build></model>"#
            )
        };
        let mut deep = String::new();
        for i in 1..=300 {
            deep.push_str(&format!(
                r#"<object id="{i}"><components><component objectid="{}"/></components></object>"#,
                i + 1
            ));
        }
        deep.push_str(r#"<object id="301"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>"#);
        let deep = package(wrap(deep));
        assert_eq!(
            read_web_model(
                fixture(&deep),
                Path::new("x.3mf"),
                "x.3mf",
                WebImportLimits::default()
            )
            .err()
            .as_deref(),
            Some("resource_limit")
        );
        let cycle = package(wrap(r#"<object id="1"><components><component objectid="2"/></components></object><object id="2"><components><component objectid="1"/></components></object>"#.into()));
        assert_eq!(
            read_web_model(
                fixture(&cycle),
                Path::new("x.3mf"),
                "x.3mf",
                WebImportLimits::default()
            )
            .err()
            .as_deref(),
            Some("invalid")
        );
    }
}

#[cfg(test)]
mod trash_scan_tests {
    use super::*;
    #[test]
    fn unicode_share_selection_keeps_the_extracted_spelling() {
        let root = crate::unique_test_dir("unicode_selected");
        let listed = root.join("Gru\u{308}n.obj");
        let selected = root.join("Grün.obj");
        std::fs::write(&listed, b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        // On normalization-sensitive disks give both spellings the same contents,
        // and walk only the decomposed name. On APFS use the actual directory walk.
        let walk = if cfg!(target_os = "macos") {
            root.clone()
        } else {
            crate::fs_portable::set_fold_unicode(Some(true));
            std::fs::hard_link(&listed, &selected).unwrap();
            listed
        };
        let mut conn = db::connect_in_memory().unwrap();
        let result = import_many_selected(
            &mut &mut conn,
            vec![walk],
            ImportMode::Atomic,
            None,
            Some(std::slice::from_ref(&selected)),
        )
        .unwrap();
        assert_eq!(result.imported.len(), 1);
        assert_eq!(result.imported[0].path, selected.to_string_lossy());
        assert!(result.skipped.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missed_selected_model_is_reported_once() {
        let root = crate::unique_test_dir("missing_selection");
        let trash = root.join(".katalog-papierkorb");
        std::fs::create_dir(&trash).unwrap();
        let model = trash.join("hidden.obj");
        let companion = trash.join("notes.txt");
        std::fs::write(&model, b"model").unwrap();
        std::fs::write(&companion, b"notes").unwrap();
        let mut conn = db::connect_in_memory().unwrap();
        let result = import_many_selected(
            &mut &mut conn,
            vec![root.clone()],
            ImportMode::Atomic,
            None,
            Some(&[model.clone(), companion]),
        )
        .unwrap();
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(result.skipped[0].reason, SkipReason::Failed);
        assert_eq!(result.skipped[0].path, model.to_string_lossy());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn collect_excludes_only_named_web_trash_subtree() {
        let root = crate::unique_test_dir("trash_collect");
        for name in [".katalog-papierkorb", ".other", "normal"] {
            std::fs::create_dir(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("model.stl"), b"x").unwrap();
        }
        let mut out = Vec::new();
        collect_supported_files(&root, &mut out);
        assert_eq!(out.len(), 2);
        assert!(out.contains(&root.join(".other/model.stl")));
        out.clear();
        collect_supported_files(&root.join(".katalog-papierkorb"), &mut out);
        assert!(out.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
