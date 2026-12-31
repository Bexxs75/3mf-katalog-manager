//! Reading a stored companion file safely. The desktop commands and the web server
//! share these checks, so both agree on which file a row may open: the row must
//! describe an allowed companion, belong to the genuine `_extras` folder of its
//! model, and the file must be a regular file whose content matches its type.
//! A caller never passes a path: everything comes from the database row.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;

use crate::companions::{
    classify, extras_dir_for, lowercase_extension, validate_stored_fields, CompanionKind, Refusal,
    CONTENT_CHECK_BYTES, MAX_COMPANIONS_PER_MODEL,
};
use crate::db;
use crate::db::models::CompanionRecord;
use crate::safe_file;

/// Largest image sent to the preview; bigger pictures are opened or downloaded instead.
pub const MAX_PREVIEW_BYTES: u64 = 10 * 1024 * 1024;

/// Windows and macOS volumes are usually case-insensitive.
pub const CASE_INSENSITIVE_PATHS: bool = cfg!(any(windows, target_os = "macos"));

/// Why the `_extras` folder of a model cannot be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderProblem {
    Unverifiable,
    NotReal,
    Elsewhere,
    ModelPathInvalid,
}

/// Why a stored companion cannot be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowError {
    /// The row is malformed (wrong type, name or location).
    Invalid,
    /// The row sits in the trash.
    Trashed,
    ModelMissing,
    /// The model is in the trash; its files are not served.
    ModelTrashed,
    ModelPathInvalid,
    /// The file is not in the `_extras` folder of its model.
    NotInModelFolder,
    Folder(FolderProblem),
    /// Gone, a link, a hard link with several names, or not a regular file.
    NotAFile,
    Unreadable,
    TooLarge,
    Content(Refusal),
}

pub fn image_mime(name: &str) -> &'static str {
    match lowercase_extension(name).as_deref() {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    }
}

/// Reads at most the first [`CONTENT_CHECK_BYTES`] of an open file.
pub fn read_head(file: &mut File) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::new();
    Read::by_ref(file)
        .take(CONTENT_CHECK_BYTES as u64)
        .read_to_end(&mut head)?;
    Ok(head)
}

/// Whether two folder paths name the same folder, by the same rule everywhere.
pub fn same_dir_with(a: &Path, b: &Path, case_insensitive: bool) -> bool {
    let (a, b) = (
        crate::import::placement::comparison_path(a),
        crate::import::placement::comparison_path(b),
    );
    if case_insensitive {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

pub fn same_dir(a: &Path, b: &Path) -> bool {
    same_dir_with(a, b, CASE_INSENSITIVE_PATHS)
}

/// Why `dir` cannot be trusted as the companion folder `expected` (the `_extras` folder
/// next to a model). A link in place of the folder, or a model folder reached through a
/// different route, would make a file operation land on someone else's file. A folder
/// that does not exist is fine: there is nothing to touch.
pub fn extras_dir_problem(dir: &Path, expected: &Path) -> Option<FolderProblem> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return Some(FolderProblem::Unverifiable),
    };
    if !meta.is_dir() {
        return Some(FolderProblem::NotReal);
    }
    let (Some(model_dir), Some(name)) = (expected.parent(), expected.file_name()) else {
        return Some(FolderProblem::ModelPathInvalid);
    };
    let (Ok(resolved_dir), Ok(resolved_model_dir)) = (dir.canonicalize(), model_dir.canonicalize())
    else {
        return Some(FolderProblem::Unverifiable);
    };
    if !same_dir(&resolved_dir, &resolved_model_dir.join(name)) {
        return Some(FolderProblem::Elsewhere);
    }
    None
}

/// Structure of the row and not in the trash.
pub fn check_row_state(row: &CompanionRecord) -> Result<CompanionKind, RowError> {
    let kind =
        validate_stored_fields(&row.name, &row.path, &row.kind).map_err(|_| RowError::Invalid)?;
    if row.deleted_at.is_some() {
        return Err(RowError::Trashed);
    }
    Ok(kind)
}

/// The folder of a stored companion must be exactly the genuine `_extras` folder of the
/// model the row belongs to, before any file in it is opened or read. Returns the model's
/// trash state so a web caller can refuse trashed models.
pub fn check_row_folder(conn: &Connection, row: &CompanionRecord) -> Result<bool, RowError> {
    let model = db::get_file(conn, row.file_id)
        .map_err(|_| RowError::ModelMissing)?
        .ok_or(RowError::ModelMissing)?;
    let expected = extras_dir_for(Path::new(&model.path)).ok_or(RowError::ModelPathInvalid)?;
    let dir = Path::new(&row.path).parent().ok_or(RowError::Invalid)?;
    if !same_dir(dir, &expected) {
        return Err(RowError::NotInModelFolder);
    }
    match extras_dir_problem(dir, &expected) {
        Some(problem) => Err(RowError::Folder(problem)),
        None => Ok(model.deleted_at.is_some()),
    }
}

/// Opens the file of a checked row and reads its head. `strict` (the web) opens the
/// folder first (`O_DIRECTORY|O_NOFOLLOW`, same inode as the canonical folder that was
/// checked) and the file relative to it with `O_NOFOLLOW`, and refuses a file with several
/// hard links; `roots` is then checked against where the opened file really is. This
/// narrows, but does not close, a race with someone who can rewrite the catalog tree:
/// the roots must not be writable by untrusted users. Without `strict`, a symlink is
/// refused by a prior metadata check only. The returned handle is the one that was checked.
pub fn open_row_file(
    row: &CompanionRecord,
    kind: CompanionKind,
    max_bytes: u64,
    strict: bool,
    roots: Option<&[PathBuf]>,
) -> Result<(File, Vec<u8>), RowError> {
    let path = Path::new(&row.path);
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(RowError::NotAFile);
    }
    let mut file = if strict {
        open_strict(path, roots, || {})?
    } else {
        safe_file::open_regular(path).map_err(|_| RowError::Unreadable)?
    };
    let meta = file.metadata().map_err(|_| RowError::Unreadable)?;
    if !meta.is_file() {
        return Err(RowError::NotAFile);
    }
    #[cfg(unix)]
    if strict {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(RowError::NotAFile);
        }
    }
    if meta.len() > max_bytes {
        return Err(RowError::TooLarge);
    }
    let head = read_head(&mut file).map_err(|_| RowError::Unreadable)?;
    let checked = classify(&row.name, &head).map_err(RowError::Content)?;
    if checked != kind {
        return Err(RowError::Content(Refusal::Content));
    }
    Ok((file, head))
}

/// Whether `dir` (resolved) lies below one of the configured roots.
pub fn dir_in_roots(dir: &Path, roots: &[PathBuf]) -> bool {
    let Ok(canonical) = dir.canonicalize() else {
        return false;
    };
    roots.iter().any(|root| {
        root.canonicalize()
            .is_ok_and(|root| canonical.starts_with(root))
    })
}

#[cfg(unix)]
fn open_strict(
    path: &Path,
    roots: Option<&[PathBuf]>,
    between: impl FnOnce(),
) -> Result<File, RowError> {
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(RowError::NotAFile);
    };
    let canonical = dir.canonicalize().map_err(|_| RowError::NotInModelFolder)?;
    if roots.is_some_and(|r| !dir_in_roots(&canonical, r)) {
        return Err(RowError::NotInModelFolder);
    }
    let checked = std::fs::symlink_metadata(&canonical).map_err(|_| RowError::Unreadable)?;
    if !checked.is_dir() {
        return Err(RowError::Folder(FolderProblem::NotReal));
    }
    between();
    let c_dir = CString::new(canonical.as_os_str().as_bytes()).map_err(|_| RowError::Invalid)?;
    let c_name = CString::new(name.as_bytes()).map_err(|_| RowError::Invalid)?;
    // SAFETY: valid NUL-terminated strings; the descriptors are wrapped at once.
    let dir_fd = unsafe {
        libc::open(
            c_dir.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if dir_fd < 0 {
        return Err(RowError::Folder(FolderProblem::NotReal));
    }
    let dir_fd = unsafe { OwnedFd::from_raw_fd(dir_fd) };
    let opened = File::from(dir_fd.try_clone().map_err(|_| RowError::Unreadable)?)
        .metadata()
        .map_err(|_| RowError::Unreadable)?;
    if opened.dev() != checked.dev() || opened.ino() != checked.ino() {
        return Err(RowError::Folder(FolderProblem::Elsewhere));
    }
    let fd = unsafe {
        libc::openat(
            dir_fd.as_raw_fd(),
            c_name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        let error = std::io::Error::last_os_error();
        return Err(if error.raw_os_error() == Some(libc::ELOOP) {
            RowError::NotAFile
        } else {
            RowError::Unreadable
        });
    }
    let file = unsafe { File::from_raw_fd(fd) };
    // Where the opened file really is, where the system can tell (Linux).
    #[cfg(target_os = "linux")]
    if let (Some(roots), Ok(real)) = (
        roots,
        std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())),
    ) {
        if !roots
            .iter()
            .any(|root| root.canonicalize().is_ok_and(|root| real.starts_with(root)))
        {
            return Err(RowError::NotInModelFolder);
        }
    }
    Ok(file)
}

#[cfg(not(unix))]
fn open_strict(
    path: &Path,
    roots: Option<&[PathBuf]>,
    between: impl FnOnce(),
) -> Result<File, RowError> {
    if roots.is_some_and(|r| !path.parent().is_some_and(|d| dir_in_roots(d, r))) {
        return Err(RowError::NotInModelFolder);
    }
    between();
    safe_file::open_regular(path).map_err(|_| RowError::Unreadable)
}

/// Everything the web needs before it serves a companion: the row exists and belongs to
/// a live model, the folder is genuine and inside a configured root, and the file passes
/// the strict open. Returns the row, its kind and the open handle.
pub fn open_for_web(
    conn: &Connection,
    companion_id: i64,
    roots: &[PathBuf],
    max_bytes: u64,
) -> Result<(CompanionRecord, CompanionKind, File, Vec<u8>), RowError> {
    let row = db::companions::get_companion(conn, companion_id)
        .map_err(|_| RowError::Invalid)?
        .ok_or(RowError::Invalid)?;
    let kind = check_row_state(&row)?;
    if check_row_folder(conn, &row)? {
        return Err(RowError::ModelTrashed);
    }
    let (file, head) = open_row_file(&row, kind, max_bytes, true, Some(roots))?;
    Ok((row, kind, file, head))
}

/// What the web shows for one companion: no server path.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WebCompanion {
    pub id: String,
    pub file_id: String,
    pub name: String,
    pub kind: String,
    pub size_bytes: Option<i64>,
    pub added_at: String,
    /// The file is gone from disk or fails the safety checks; it is listed but not served.
    pub missing: bool,
    /// Whether to request a picture. CAD files may lack an embedded preview.
    pub previewable: bool,
    /// Set for a file that was removed on its own and still waits in the trash.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
    /// Only for removed files: the web can bring it back (the desktop's trash is its own).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restorable: Option<bool>,
}

/// Active companions of a live model, then the ones removed on their own. A trashed
/// model lists none.
pub fn list_for_web(
    conn: &Connection,
    file_id: i64,
    roots: &[PathBuf],
) -> Result<Vec<WebCompanion>, RowError> {
    list_for_web_with(conn, file_id, roots, false)
}

/// `include_removed` appends the files that were removed on their own, for the file-management UI.
pub fn list_for_web_with(
    conn: &Connection,
    file_id: i64,
    roots: &[PathBuf],
    include_removed: bool,
) -> Result<Vec<WebCompanion>, RowError> {
    let model = db::get_file(conn, file_id)
        .map_err(|_| RowError::ModelMissing)?
        .ok_or(RowError::ModelMissing)?;
    if model.deleted_at.is_some() {
        return Ok(Vec::new());
    }
    let rows =
        db::companions::list_active_companions_limited(conn, file_id, MAX_COMPANIONS_PER_MODEL)
            .map_err(|_| RowError::ModelMissing)?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let Ok(kind) = check_row_state(&row) else {
            continue;
        };
        let genuine = check_row_folder(conn, &row).is_ok()
            && Path::new(&row.path)
                .parent()
                .is_some_and(|d| dir_in_roots(d, roots));
        let present = genuine && std::fs::symlink_metadata(&row.path).is_ok_and(|m| m.is_file());
        let size = row.size_bytes.filter(|s| *s >= 0);
        out.push(WebCompanion {
            id: row.id.to_string(),
            file_id: row.file_id.to_string(),
            kind: kind.as_str().to_owned(),
            previewable: present
                && ((kind == CompanionKind::Image && size.is_some_and(|s| s as u64 <= MAX_PREVIEW_BYTES))
                    || cad_entry(&row.name).is_some()),
            missing: !present,
            size_bytes: row.size_bytes,
            added_at: row.added_at,
            name: row.name,
            deleted_at: None,
            restorable: None,
        });
    }
    if !include_removed {
        return Ok(out);
    }
    let removed = db::companions::list_trashed_files_of_model(conn, file_id)
        .map_err(|_| RowError::ModelMissing)?;
    for row in removed.into_iter().take(MAX_COMPANIONS_PER_MODEL as usize) {
        let Ok(kind) = validate_stored_fields(&row.name, &row.path, &row.kind) else {
            continue;
        };
        // Restoring from the web trash exists on Linux only (the web server's platform); elsewhere the desktop restores.
        #[cfg(target_os = "linux")]
        let restorable =
            crate::fsops::web_restorable(roots, &model.path, row.id, row.trash_path.as_deref());
        #[cfg(not(target_os = "linux"))]
        let restorable = false;
        out.push(WebCompanion {
            id: row.id.to_string(),
            file_id: row.file_id.to_string(),
            kind: kind.as_str().to_owned(),
            previewable: false,
            missing: false,
            size_bytes: row.size_bytes,
            added_at: row.added_at,
            name: row.name,
            deleted_at: row.deleted_at,
            restorable: Some(restorable),
        });
    }
    Ok(out)
}

fn cad_entry(name: &str) -> Option<&'static str> {
    match lowercase_extension(name).as_deref()? {
        "fcstd" => Some("thumbnails/Thumbnail.png"),
        "sc" => Some("cache/thumbnail.png"),
        _ => None,
    }
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// Only classic, single-disk ZIPs with absolute offsets. Never build an archive
/// index or allocate from a ZIP64 count or extensible data sector.
fn cad_directory(file: &mut File) -> Option<(Vec<u8>, u64, u16)> {
    let len = file.seek(SeekFrom::End(0)).ok()?;
    let mut tail = vec![0; len.min(65536 + 22) as usize];
    let start = len - tail.len() as u64;
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut tail).ok()?;
    let pos = tail
        .windows(22)
        .enumerate()
        .rev()
        .find_map(|(pos, record)| {
            (record.starts_with(b"PK\x05\x06")
                && pos + 22 + usize::from(le16(record, 20)?) == tail.len())
            .then_some(pos)
        })?;
    let end = start + pos as u64;
    // With a maximum-length comment the locator can precede the search window.
    let mut signature = [0; 4];
    file.seek(SeekFrom::Start(end.checked_sub(20)?)).ok()?;
    file.read_exact(&mut signature).ok()?;
    let record = tail.get(pos..)?;
    let count = le16(record, 10)?;
    let size = le32(record, 12)?;
    let offset = le32(record, 16)?;
    if signature == *b"PK\x06\x07"
        || le32(record, 4)? != 0
        || le16(record, 8)? != count
        || usize::from(count) > crate::archive::MAX_ENTRIES
        || size > 8 * 1024 * 1024
        || offset == u32::MAX
        || u64::from(offset) + u64::from(size) != end
    {
        return None;
    }
    let mut directory = vec![0; size as usize];
    file.seek(SeekFrom::Start(offset.into())).ok()?;
    file.read_exact(&mut directory).ok()?;
    Some((directory, offset.into(), count))
}

fn cad_thumbnail(file: &mut File, name: &[u8]) -> Option<Vec<u8>> {
    const LIMIT: u32 = 1024 * 1024;
    let (directory, directory_start, count) = cad_directory(file)?;
    let mut rest = directory.as_slice();
    let mut found = None;
    for _ in 0..count {
        let (header, fields) = rest.split_first_chunk::<46>()?;
        if !header.starts_with(b"PK\x01\x02")
            || le16(header, 34)? != 0
            || le32(header, 20)? == u32::MAX
            || le32(header, 24)? == u32::MAX
            || le32(header, 42)? == u32::MAX
        {
            return None;
        }
        let n = usize::from(le16(header, 28)?);
        let extra = usize::from(le16(header, 30)?);
        let comment = usize::from(le16(header, 32)?);
        rest = fields.get(n + extra + comment..)?;
        if fields.get(..n)? == name {
            found = Some(header);
        }
    }
    if !rest.is_empty() {
        return None;
    }
    let header = found?;
    let flags = le16(header, 8)?;
    let method = le16(header, 10)?;
    let compressed = le32(header, 20)?;
    let size = le32(header, 24)?;
    let offset = u64::from(le32(header, 42)?);
    if flags & 1 != 0 || !matches!(method, 0 | 8) || compressed > LIMIT || size > LIMIT {
        return None;
    }

    let mut local = [0; 30];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut local).ok()?;
    let data = offset + 30 + name.len() as u64 + u64::from(le16(&local, 28)?);
    if !local.starts_with(b"PK\x03\x04")
        || le16(&local, 6)? != flags
        || le16(&local, 8)? != method
        || le32(&local, 18)? == u32::MAX
        || le32(&local, 22)? == u32::MAX
        // With a data descriptor, local sizes and CRC can be zero.
        || (flags & 8 == 0 && local[14..26] != header[16..28])
        || usize::from(le16(&local, 26)?) != name.len()
        || data + u64::from(compressed) > directory_start
    {
        return None;
    }
    let mut local_name = vec![0; name.len()];
    file.read_exact(&mut local_name).ok()?;
    if local_name != name {
        return None;
    }
    file.seek(SeekFrom::Start(data)).ok()?;
    let mut bytes = vec![0; compressed as usize];
    file.read_exact(&mut bytes).ok()?;
    let png = if method == 8 {
        let mut output = vec![0; size as usize];
        let mut decoder = flate2::Decompress::new(false);
        let status = decoder
            .decompress(&bytes, &mut output, flate2::FlushDecompress::Finish)
            .ok()?;
        if status != flate2::Status::StreamEnd
            || decoder.total_in() != u64::from(compressed)
            || decoder.total_out() != u64::from(size)
        {
            return None;
        }
        output
    } else {
        bytes
    };
    let mut crc = flate2::Crc::new();
    crc.update(&png);
    (png.len() == size as usize && crc.sum() == le32(header, 16)?).then_some(png)
}

/// Read from the checked handle only. The webview decodes the PNG and falls back
/// to the attachment icon if the pixel data is corrupt.
fn cad_png(file: &mut File, entry: &str) -> Option<Vec<u8>> {
    let png = cad_thumbnail(file, entry.as_bytes())?;
    // Signature, IHDR, at least one data chunk and IEND.
    if png.len() < 57
        || !png.starts_with(b"\x89PNG\r\n\x1a\n")
        || png.get(8..16)? != b"\0\0\0\rIHDR"
        || !png.ends_with(b"\0\0\0\0IEND\xae\x42\x60\x82")
    {
        return None;
    }
    let width = u32::from_be_bytes(png.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(png.get(20..24)?.try_into().ok()?);
    ((1..=1024).contains(&width) && (1..=1024).contains(&height)).then_some(png)
}

/// A missing embedded picture is a normal result. Never send the container itself.
pub fn preview_data_uri(
    file: &mut File,
    head: Vec<u8>,
    kind: CompanionKind,
    name: &str,
) -> Result<Option<String>, RowError> {
    use base64::Engine;
    match kind {
        CompanionKind::Image => image_data_uri(file, head, name).map(Some),
        CompanionKind::Other => {
            let entry = cad_entry(name).ok_or(RowError::Invalid)?;
            Ok(cad_png(file, entry).map(|png| {
                format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
            }))
        }
        _ => Err(RowError::Invalid),
    }
}

/// The picture as a data URI for the preview: images only, capped at [`MAX_PREVIEW_BYTES`].
pub fn image_data_uri(file: &mut File, head: Vec<u8>, name: &str) -> Result<String, RowError> {
    use base64::Engine;
    let mut bytes = head;
    Read::by_ref(file)
        .take(MAX_PREVIEW_BYTES + 1 - (bytes.len() as u64).min(MAX_PREVIEW_BYTES))
        .read_to_end(&mut bytes)
        .map_err(|_| RowError::Unreadable)?;
    if bytes.len() as u64 > MAX_PREVIEW_BYTES {
        return Err(RowError::TooLarge);
    }
    Ok(format!(
        "data:{};base64,{}",
        image_mime(name),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Sniffs nothing: the download type comes from the stored kind, never from the file.
/// Images keep their image type, everything else (PDF, text, other formats) is served as opaque bytes.
pub fn download_content_type(kind: CompanionKind, name: &str) -> &'static str {
    match kind {
        CompanionKind::Image => image_mime(name),
        CompanionKind::Pdf | CompanionKind::Text | CompanionKind::Other => {
            "application/octet-stream"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companions::kind_for_extension;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

    fn thumbnail_png() -> Vec<u8> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
            .unwrap()
    }

    fn thumbnail_zip(method: zip::CompressionMethod, padding: usize) -> Vec<u8> {
        use std::io::{Cursor, Write};
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(method);
        zip.start_file("cache/thumbnail.png", options).unwrap();
        zip.write_all(&thumbnail_png()).unwrap();
        zip.write_all(&vec![0; padding]).unwrap();
        zip.finish().unwrap().into_inner()
    }

    fn sc_preview(bytes: &[u8]) -> Option<String> {
        use std::io::Write;
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(bytes).unwrap();
        preview_data_uri(&mut file, Vec::new(), CompanionKind::Other, "part.sc").unwrap()
    }

    #[test]
    fn cad_preview_reads_stored_and_deflated_with_comment() {
        for method in [
            zip::CompressionMethod::Stored,
            zip::CompressionMethod::Deflated,
        ] {
            let mut bytes = thumbnail_zip(method, 0);
            let comment = b"PK\x05\x06 followed by a false end record";
            let n = bytes.len();
            bytes[n - 2..].copy_from_slice(&(comment.len() as u16).to_le_bytes());
            bytes.extend_from_slice(comment);
            assert!(sc_preview(&bytes).is_some());
        }
    }

    #[test]
    fn cad_preview_rejects_locator_before_maximum_comment_window() {
        let mut bytes = thumbnail_zip(zip::CompressionMethod::Stored, 0);
        let end = bytes.len() - 22;
        let central = le32(&bytes, end + 16).unwrap() as usize;
        // Put the locator in an otherwise valid entry comment so offsets still agree.
        bytes[central + 32..central + 34].copy_from_slice(&20u16.to_le_bytes());
        let size = (end - central + 20) as u32;
        bytes[end + 12..end + 16].copy_from_slice(&size.to_le_bytes());
        bytes[end + 20..].copy_from_slice(&u16::MAX.to_le_bytes());
        bytes.splice(end..end, [0; 20]);
        bytes.resize(bytes.len() + usize::from(u16::MAX), 0);
        assert!(sc_preview(&bytes).is_some());
        bytes[end..end + 4].copy_from_slice(b"PK\x06\x07");
        assert!(sc_preview(&bytes).is_none());
    }

    #[test]
    fn cad_preview_rejects_zip64_and_invalid_ranges() {
        let bytes = thumbnail_zip(zip::CompressionMethod::Stored, 0);
        let end = bytes.len() - 22;
        let central = le32(&bytes, end + 16).unwrap() as usize;
        assert!(sc_preview(&bytes[..end + 21]).is_none());
        for (at, patch) in [
            (end + 8, &[0xff; 4][..]),
            (end + 12, &[0xff; 4]),
            (end + 16, &[0xff; 4]),
            (end + 12, &[1; 4]),
            (end + 16, &[0; 4]),
            (central + 20, &[0xff; 4]),
            (central + 24, &[0xff; 4]),
            (central + 42, &[0xff; 4]),
            (central + 28, &[0xff; 2]),
            (central + 30, &[0xff; 2]),
            (central + 32, &[0xff; 2]),
            (central + 8, &[1]),
            (central + 10, &[12]),
            (26, &[0xff; 2]),
            (28, &[0xff; 2]),
            (30, &[0]),
        ] {
            let mut bad = bytes.clone();
            bad[at..at + patch.len()].copy_from_slice(patch);
            assert!(sc_preview(&bad).is_none(), "patch at {at}");
        }
    }

    #[test]
    fn cad_preview_rejects_deflate_bomb_with_forged_sizes() {
        let mut bytes = thumbnail_zip(zip::CompressionMethod::Deflated, 2 * 1024 * 1024);
        let central = le32(&bytes, bytes.len() - 6).unwrap() as usize;
        // The declared prefix alone is a valid PNG, including its ZIP checksum.
        let png = thumbnail_png();
        let mut crc = flate2::Crc::new();
        crc.update(&png);
        for at in [14, central + 16] {
            bytes[at..at + 4].copy_from_slice(&crc.sum().to_le_bytes());
            bytes[at + 8..at + 12].copy_from_slice(&(png.len() as u32).to_le_bytes());
        }
        assert!(sc_preview(&bytes).is_none());
    }

    fn cad_preview(entries: usize, padding: usize, model_bytes: u64) -> Option<String> {
        use std::io::Write;

        let mut zip = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("thumbnails/Thumbnail.png", options).unwrap();
        zip.write_all(&thumbnail_png()).unwrap();
        let suffix = "x".repeat(padding);
        for i in 0..entries {
            zip.start_file(format!("{i}{suffix}"), options).unwrap();
        }
        std::io::copy(&mut std::io::repeat(0).take(model_bytes), &mut zip).unwrap();
        let mut file = zip.finish().unwrap();
        file.rewind().unwrap();
        let head = read_head(&mut file).unwrap();
        preview_data_uri(&mut file, head, CompanionKind::Other, "part.FCStd").unwrap()
    }

    #[test]
    fn cad_preview_skips_too_many_entries() {
        // The thumbnail itself adds one more entry.
        assert!(cad_preview(crate::archive::MAX_ENTRIES, 0, 0).is_none());
    }

    #[test]
    fn cad_preview_skips_a_huge_directory_with_few_entries() {
        assert!(cad_preview(150, 60_000, 0).is_none());
    }

    #[test]
    fn cad_preview_shows_for_a_large_assembly() {
        // FreeCAD stores one entry per shape.
        assert!(cad_preview(9_000, 40, 0).is_some());
    }

    #[test]
    fn cad_preview_seeks_past_large_model_data() {
        assert!(cad_preview(1, 0, 10 * 1024 * 1024).is_some());
    }

    struct Fx {
        dir: PathBuf,
        conn: Connection,
        model: i64,
        extras: PathBuf,
    }
    impl Drop for Fx {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    fn fx() -> Fx {
        let dir = std::env::temp_dir().join(format!(
            "companion-read-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let conn = db::connect(&dir.join("catalog.db")).unwrap();
        let model_path = dir.join("Foo.3mf");
        std::fs::write(&model_path, b"x").unwrap();
        let model =
            db::test_insert_minimal_file(&conn, model_path.to_str().unwrap(), None).unwrap();
        let extras = dir.join("Foo_extras");
        std::fs::create_dir(&extras).unwrap();
        Fx {
            dir,
            conn,
            model,
            extras,
        }
    }
    impl Fx {
        fn add(&self, name: &str, body: &[u8]) -> i64 {
            let path = self.extras.join(name);
            std::fs::write(&path, body).unwrap();
            let kind = kind_for_extension(&lowercase_extension(name).unwrap()).unwrap();
            db::companions::insert_companion(
                &self.conn,
                self.model,
                name,
                path.to_str().unwrap(),
                kind.as_str(),
                Some(body.len() as i64),
                "now",
            )
            .unwrap()
        }
        fn roots(&self) -> Vec<PathBuf> {
            vec![self.dir.clone()]
        }
        fn open(
            &self,
            id: i64,
        ) -> Result<(CompanionRecord, CompanionKind, File, Vec<u8>), RowError> {
            open_for_web(&self.conn, id, &self.roots(), 1 << 20)
        }
    }

    #[test]
    fn a_genuine_companion_opens() {
        let f = fx();
        let id = f.add("pic.png", PNG);
        let (row, kind, _, head) = f.open(id).unwrap();
        assert_eq!((row.name.as_str(), kind), ("pic.png", CompanionKind::Image));
        assert_eq!(head, PNG);
    }

    #[test]
    fn unknown_trashed_and_foreign_rows_are_refused() {
        let f = fx();
        assert_eq!(f.open(999).err(), Some(RowError::Invalid));
        let id = f.add("pic.png", PNG);
        f.conn
            .execute(
                "UPDATE companion_files SET deleted_at='x' WHERE id=?1",
                [id],
            )
            .unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::Trashed));
        let other = f.add("b.png", PNG);
        assert_eq!(
            open_for_web(
                &f.conn,
                other,
                &[PathBuf::from("/nonexistent-root")],
                1 << 20
            )
            .err(),
            Some(RowError::NotInModelFolder)
        );
    }

    #[test]
    fn a_row_outside_the_model_folder_is_refused() {
        let f = fx();
        let other = f.dir.join("Bar_extras");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("s.png"), PNG).unwrap();
        let id = db::companions::insert_companion(
            &f.conn,
            f.model,
            "s.png",
            other.join("s.png").to_str().unwrap(),
            "image",
            None,
            "now",
        )
        .unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::NotInModelFolder));
    }

    #[test]
    fn traversal_in_the_stored_path_is_refused() {
        let f = fx();
        std::fs::write(f.dir.join("s.png"), PNG).unwrap();
        let path = format!("{}/../s.png", f.extras.display());
        let id = db::companions::insert_companion(
            &f.conn, f.model, "s.png", &path, "image", None, "now",
        )
        .unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::Invalid));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_file_or_folder_is_refused() {
        let f = fx();
        let id = f.add("pic.png", PNG);
        let real = f.dir.join("real.png");
        std::fs::write(&real, PNG).unwrap();
        std::fs::remove_file(f.extras.join("pic.png")).unwrap();
        std::os::unix::fs::symlink(&real, f.extras.join("pic.png")).unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::NotAFile));
        // folder replaced by a link to a look-alike
        let g = fx();
        let id = g.add("pic.png", PNG);
        let moved = g.dir.join("elsewhere");
        std::fs::rename(&g.extras, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &g.extras).unwrap();
        assert_eq!(
            g.open(id).err(),
            Some(RowError::Folder(FolderProblem::NotReal))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_hard_linked_file_is_refused() {
        let f = fx();
        let id = f.add("pic.png", PNG);
        std::fs::hard_link(f.extras.join("pic.png"), f.dir.join("alias.png")).unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::NotAFile));
    }

    #[test]
    fn content_must_match_and_size_is_capped() {
        let f = fx();
        let id = f.add("pic.png", PNG);
        std::fs::write(f.extras.join("pic.png"), b"MZ not a picture").unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::Content(Refusal::Content)));
        std::fs::write(f.extras.join("pic.png"), [PNG, &[0u8; 100][..]].concat()).unwrap();
        assert_eq!(
            open_for_web(&f.conn, id, &f.roots(), 50).err(),
            Some(RowError::TooLarge)
        );
    }

    #[test]
    fn a_trashed_model_serves_nothing_and_lists_nothing() {
        let f = fx();
        let id = f.add("pic.png", PNG);
        f.conn
            .execute("UPDATE files SET deleted_at='x'", [])
            .unwrap();
        assert_eq!(f.open(id).err(), Some(RowError::ModelTrashed));
        assert!(list_for_web(&f.conn, f.model, &f.roots())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn the_listing_hides_trashed_rows_and_paths_and_flags_missing_files() {
        let f = fx();
        let a = f.add("b.png", PNG);
        let gone = f.add("a.pdf", b"%PDF-1");
        let trashed = f.add("c.txt", b"hi");
        f.conn
            .execute(
                "UPDATE companion_files SET deleted_at='x' WHERE id=?1",
                [trashed],
            )
            .unwrap();
        std::fs::remove_file(f.extras.join("a.pdf")).unwrap();
        let plain = list_for_web(&f.conn, f.model, &f.roots()).unwrap();
        assert_eq!(
            plain.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            vec!["a.pdf", "b.png"],
            "the plain listing hides removed rows"
        );
        let list = list_for_web_with(&f.conn, f.model, &f.roots(), true).unwrap();
        // The removed one is listed last, with its timestamp and without any path.
        assert_eq!(
            list.iter()
                .map(|c| (c.name.as_str(), c.missing))
                .collect::<Vec<_>>(),
            vec![("a.pdf", true), ("b.png", false), ("c.txt", false)]
        );
        assert_eq!(list[2].deleted_at.as_deref(), Some("x"));
        assert_eq!(
            list[2].restorable,
            Some(cfg!(target_os = "linux")),
            "no trash file: only the row comes back"
        );
        assert!(list[0].deleted_at.is_none() && list[0].restorable.is_none());
        f.conn
            .execute("UPDATE companion_files SET trash_path='/desktop/trash/companion-3-x.txt' WHERE id=?1", [trashed])
            .unwrap();
        assert_eq!(
            list_for_web_with(&f.conn, f.model, &f.roots(), true).unwrap()[2].restorable,
            Some(false),
            "the desktop's trash"
        );
        assert_eq!(list[1].id, a.to_string());
        assert_eq!(list[0].id, gone.to_string());
        assert!(list[1].previewable && !list[0].previewable && !list[2].previewable);
        assert!(!serde_json::to_string(&list)
            .unwrap()
            .contains(f.dir.to_str().unwrap()));
        assert_eq!(
            list_for_web(&f.conn, 424242, &f.roots()).err(),
            Some(RowError::ModelMissing)
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_listing_flags_a_symlinked_folder_and_a_folder_outside_the_roots() {
        let f = fx();
        f.add("pic.png", PNG);
        assert!(!list_for_web(&f.conn, f.model, &f.roots()).unwrap()[0].missing);
        assert!(
            list_for_web(&f.conn, f.model, &[PathBuf::from("/nonexistent-root")]).unwrap()[0]
                .missing
        );
        let moved = f.dir.join("moved");
        std::fs::rename(&f.extras, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &f.extras).unwrap();
        let list = list_for_web(&f.conn, f.model, &f.roots()).unwrap();
        assert!(list[0].missing && !list[0].previewable);
    }

    #[cfg(unix)]
    #[test]
    fn the_strict_open_itself_refuses_a_symlink_name() {
        // Independent of the lstat pre-check in `open_row_file`.
        let f = fx();
        std::fs::write(f.dir.join("real.png"), PNG).unwrap();
        std::os::unix::fs::symlink(f.dir.join("real.png"), f.extras.join("link.png")).unwrap();
        assert_eq!(
            open_strict(&f.extras.join("link.png"), None, || {}).err(),
            Some(RowError::NotAFile)
        );
        std::fs::write(f.extras.join("ok.png"), PNG).unwrap();
        assert!(open_strict(&f.extras.join("ok.png"), Some(&f.roots()), || {}).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn swapping_the_folder_between_check_and_open_is_refused() {
        let f = fx();
        std::fs::write(f.extras.join("pic.png"), PNG).unwrap();
        let swapped = open_strict(&f.extras.join("pic.png"), Some(&f.roots()), || {
            // A look-alike folder with the same file name takes the place.
            let decoy = f.dir.join("decoy");
            std::fs::create_dir(&decoy).unwrap();
            std::fs::write(decoy.join("pic.png"), b"other").unwrap();
            std::fs::rename(&f.extras, f.dir.join("old")).unwrap();
            std::fs::rename(&decoy, &f.extras).unwrap();
        });
        assert_eq!(
            swapped.err(),
            Some(RowError::Folder(FolderProblem::Elsewhere))
        );
        // Replaced by a link instead.
        let g = fx();
        std::fs::write(g.extras.join("pic.png"), PNG).unwrap();
        let linked = open_strict(&g.extras.join("pic.png"), Some(&g.roots()), || {
            let old = g.dir.join("old");
            std::fs::rename(&g.extras, &old).unwrap();
            std::os::unix::fs::symlink(&old, &g.extras).unwrap();
        });
        assert_eq!(linked.err(), Some(RowError::Folder(FolderProblem::NotReal)));
    }

    #[test]
    fn the_preview_is_a_capped_data_uri() {
        let f = fx();
        let id = f.add("pic.png", PNG);
        let (_, _, mut file, head) = f.open(id).unwrap();
        let uri = image_data_uri(&mut file, head, "pic.png").unwrap();
        assert!(uri.starts_with("data:image/png;base64,"));
        let big = vec![7u8; MAX_PREVIEW_BYTES as usize];
        std::fs::write(f.extras.join("pic.png"), [PNG, &big[..]].concat()).unwrap();
        let (_, _, mut file, head) = open_for_web(&f.conn, id, &f.roots(), u64::MAX).unwrap();
        assert_eq!(
            image_data_uri(&mut file, head, "pic.png").err(),
            Some(RowError::TooLarge)
        );
    }

    #[test]
    fn downloads_never_get_a_renderable_type_except_images() {
        assert_eq!(
            download_content_type(CompanionKind::Pdf, "a.pdf"),
            "application/octet-stream"
        );
        assert_eq!(
            download_content_type(CompanionKind::Text, "a.md"),
            "application/octet-stream"
        );
        assert_eq!(
            download_content_type(CompanionKind::Other, "a.fcstd"),
            "application/octet-stream"
        );
        assert_eq!(
            download_content_type(CompanionKind::Other, "a.png"),
            "application/octet-stream",
            "the name never decides for this kind"
        );
        assert_eq!(
            download_content_type(CompanionKind::Image, "a.webp"),
            "image/webp"
        );
    }
}
