//! "Rename file" of the desktop catalog (issue #20, package P4): the checks, the rename on disk
//! (never replacing a file, a case-only change goes through an intermediate name), the companion
//! files that follow the model, the catalog row, and both rollback branches. The desktop command
//! keeps the lock and the connection; this module has no `fsops` / `upload_fs` dependency, so it
//! builds on Windows and macOS.
//!
//! Every disk access goes through [`FileRenameFs`], which the desktop implements on top of its
//! file-system boundary (`Fs`, P0a); the companion files use [`CompanionFs`] (P3). Tests use a
//! fake that fails in step n. Whether two spellings of a name are one folder (macOS, Windows) is
//! the `case_insensitive` parameter, so Linux tests cover both branches.
//!
//! [`rename_reversible`] is the flow the date rename shares: it renames, carries the companions
//! and calls the host's commit, and undoes everything when a step fails.
use std::ffi::OsString;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use unicode_normalization::UnicodeNormalization;

use crate::companion_actions::{self, CompanionFs};
use crate::db;
use crate::error_code::ErrorCode;
use crate::import::file_names::{validate_name, NameKind};
use crate::import::placement::reject_if_sensitive_path;
use crate::import::ImportError;

/// The disk operations the rename uses.
pub trait FileRenameFs {
    /// Same as `std::fs::symlink_metadata`.
    fn symlink_metadata(&self, path: &Path) -> io::Result<Metadata>;
    /// File names of a directory; an error of any entry fails the whole listing.
    fn read_dir_names(&self, dir: &Path) -> io::Result<Vec<OsString>>;
    /// Same as `std::fs::canonicalize` (only the non-Unix collision check uses it).
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;
    /// Same as `std::fs::rename`, but never replaces an existing target
    /// (see [`rename_no_replace`]); a taken target is `AlreadyExists`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// A move that never replaces its target (hard link first, copy as fallback), see
    /// `import::placement::move_file`.
    fn move_file(&self, from: &Path, to: &Path) -> io::Result<()>;
}

/// `std::fs`, 1:1.
pub struct StdFileRenameFs;

impl FileRenameFs for StdFileRenameFs {
    fn symlink_metadata(&self, path: &Path) -> io::Result<Metadata> {
        std::fs::symlink_metadata(path)
    }
    fn read_dir_names(&self, dir: &Path) -> io::Result<Vec<OsString>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            names.push(entry?.file_name());
        }
        Ok(names)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        rename_no_replace(from, to)
    }
    fn move_file(&self, from: &Path, to: &Path) -> io::Result<()> {
        crate::import::placement::move_file(from, to)
    }
}

/// Prefer an atomic exclusive rename. Without it, a racing empty directory may be replaced
/// on Unix (see [`rename_no_replace_fallback`]).
/// Linux: `renameat2(RENAME_NOREPLACE)`; macOS: `renamex_np(RENAME_EXCL)`; Windows:
/// `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` (long paths get the extended-length prefix);
/// these primitives are atomic. File systems without the flag (EINVAL/ENOTSUP/ENOSYS),
/// unsupported Windows paths and other platforms use
/// [`rename_no_replace_fallback`].
///
/// A case-only change (`foo` -> `Foo`) always takes two steps over a free intermediate
/// name ([`rename_via_intermediate`]): on a case-insensitive volume the new spelling is the entry
/// itself and an exclusive call would refuse it, and on a case-sensitive volume `Foo` is just
/// another name that must not be replaced. There is no "same entry, so replace" shortcut: any
/// identity check before a replacing rename leaves a window in which `Foo` can become foreign.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    if is_case_only(from, to) {
        // Neither step is case-only (the intermediate name has a suffix), so this does not recurse.
        return rename_via_intermediate(&StdFileRenameFs, from, to, rename_no_replace);
    }
    crate::import::rename::race_point("before-rename-step", to);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        match rename_excl_syscall(from, to) {
            // EINVAL is also what the kernel says for a folder moved into itself: when the
            // fallback has no exclusive way either, that original error is the better answer.
            Err(e) if e.raw_os_error() == Some(libc::EINVAL) => {
                return rename_no_replace_fallback(from, to).map_err(|fallback| if fallback.kind() == io::ErrorKind::Unsupported { e } else { fallback });
            }
            Err(e) if matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::ENOSYS)) => {}
            result => return result,
        }
    }
    #[cfg(windows)]
    {
        // ERROR_PATH_NOT_FOUND / ERROR_FILENAME_EXCED_RANGE: a path the call cannot take even
        // with the extended-length prefix.
        match windows_move_no_replace(from, to) {
            Err(e) if matches!(e.raw_os_error(), Some(3 | 206)) => {}
            result => return result,
        }
    }
    rename_no_replace_fallback(from, to)
}

/// The NUL-terminated UTF-16 form of `path` for the wide Windows calls. A long absolute path gets
/// the `\\?\` prefix (`\\?\UNC\` for a network path) so that it works beyond MAX_PATH; the path
/// is made absolute first because the prefix switches off the OS's own normalisation (relative
/// parts, forward slashes). Short paths stay as they are.
#[cfg(windows)]
fn extended_length_path(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    // Below MAX_PATH (260) minus room for the 8.3 name a folder needs.
    const LONG: usize = 240;
    let starts = |wide: &[u16], prefix: &str| wide.iter().copied().take(prefix.len()).eq(prefix.encode_utf16());
    let mut wide: Vec<u16> = std::path::absolute(path)?.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    if wide.len() >= LONG && !starts(&wide, r"\\?\") && !starts(&wide, r"\\.\") {
        let mut prefixed: Vec<u16> = Vec::with_capacity(wide.len() + 8);
        if starts(&wide, r"\\") {
            prefixed.extend(r"\\?\UNC\".encode_utf16());
            prefixed.extend_from_slice(&wide[2..]);
        } else {
            prefixed.extend(r"\\?\".encode_utf16());
            prefixed.extend_from_slice(&wide);
        }
        wide = prefixed;
    }
    wide.push(0);
    Ok(wide)
}

#[cfg(windows)]
fn windows_move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let (from, to) = (extended_length_path(from)?, extended_length_path(to)?);
    // Flags 0: no MOVEFILE_REPLACE_EXISTING (a taken name fails with ERROR_ALREADY_EXISTS /
    // ERROR_FILE_EXISTS = `AlreadyExists`) and no MOVEFILE_COPY_ALLOWED (same volume only).
    // SAFETY: both pointers are valid NUL-terminated UTF-16 strings for the duration of the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename_excl_syscall(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let cstr = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput));
    let (from, to) = (cstr(from)?, cstr(to)?);
    #[cfg(target_os = "linux")]
    // SAFETY: both pointers are valid NUL-terminated strings for the duration of the call.
    let result = unsafe { libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), libc::RENAME_NOREPLACE) };
    #[cfg(target_os = "macos")]
    // SAFETY: as above.
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Fallback without an exclusive rename flag.
/// - A regular file is hard-linked to the new name (fails with `AlreadyExists` if the name is
///   taken) and the old name removed afterwards; if the file system has no hard links, the file
///   is copied with `create_new` instead. A failing removal of the old name keeps the new one and
///   reports an incomplete move ([`as_move_incomplete`]).
/// - A symlink is linked the same way on Linux (`link` does not follow it there); elsewhere the
///   behaviour of `link` on a symlink differs, so it is refused.
/// - On Unix, check for an absent target before renaming a directory. POSIX protects files,
///   symlinks and non-empty directories, but a racing empty directory can be replaced.
///   Other platforms refuse directory moves here.
///
/// Only file systems without the exclusive flag, Windows paths the call cannot take and other
/// platforms get here.
pub fn rename_no_replace_fallback(from: &Path, to: &Path) -> io::Result<()> {
    let file_type = std::fs::symlink_metadata(from)?.file_type();
    crate::import::rename::race_point("before-fallback-step", to);
    if file_type.is_file() {
        return match std::fs::hard_link(from, to) {
            Ok(()) => remove_source_after_link(from, to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
            Err(_) => crate::import::placement::move_file_by_copy(from, to),
        };
    }
    if file_type.is_symlink() && cfg!(target_os = "linux") {
        return match std::fs::hard_link(from, to) {
            Ok(()) => remove_source_after_link(from, to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
            Err(e) => Err(io::Error::new(io::ErrorKind::Unsupported, format!("cannot rename a symbolic link without replacing: {e}"))),
        };
    }
    #[cfg(unix)]
    if file_type.is_dir() {
        match std::fs::symlink_metadata(to) {
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        crate::import::rename::race_point("before-fallback-dir-rename", to);
        return std::fs::rename(from, to);
    }
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "this file system cannot rename this entry without the risk of replacing another one",
    ))
}

fn remove_source_after_link(from: &Path, to: &Path) -> io::Result<()> {
    // The new name stays: removing it by name could delete an entry that took its place.
    std::fs::remove_file(from).map_err(|e| crate::import::placement::move_incomplete(from, to, e))
}

pub fn normalized_lowercase(name: &str) -> String {
    name.nfc()
        .collect::<String>()
        .to_lowercase()
        .nfc()
        .collect()
}

/// Same folder, different spelling of the name only in letter case (after Unicode normalisation).
pub fn is_case_only(old: &Path, new: &Path) -> bool {
    old.parent() == new.parent()
        && old.file_name() != new.file_name()
        && match (
            old.file_name().and_then(|s| s.to_str()),
            new.file_name().and_then(|s| s.to_str()),
        ) {
            (Some(old), Some(new)) => normalized_lowercase(old) == normalized_lowercase(new),
            _ => false,
        }
}

/// Whether `new` is taken by an entry that is not `old` itself (a case-only rename on a
/// case-insensitive volume finds `old` under the new spelling, which is no collision).
pub fn target_collides(fs: &dyn FileRenameFs, old: &Path, new: &Path) -> io::Result<bool> {
    let new_metadata = match fs.symlink_metadata(new) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
        Ok(metadata) => metadata,
    };
    if !is_case_only(old, new) {
        return Ok(true);
    }
    // Stored spelling can differ from both paths after an external rename.
    // Exactly one matching entry rules out distinct hard links and symlinks.
    let expected = normalized_lowercase(old.file_name().unwrap().to_str().unwrap());
    let mut matches = 0;
    for entry_name in fs.read_dir_names(
        old.parent()
            .ok_or_else(|| io::Error::other("missing parent"))?,
    )? {
        if entry_name
            .to_str()
            .is_some_and(|name| normalized_lowercase(name) == expected)
        {
            matches += 1;
        }
    }
    if matches != 1 {
        return Ok(true);
    }
    let old_metadata = fs.symlink_metadata(old)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(old_metadata.dev() != new_metadata.dev() || old_metadata.ino() != new_metadata.ino())
    }
    #[cfg(not(unix))]
    {
        // Canonical paths provide a stable fallback without unstable Windows
        // metadata APIs; metadata above also checks that both entries exist.
        Ok(old_metadata.file_type() != new_metadata.file_type()
            || fs.canonicalize(old)? != fs.canonicalize(new)?)
    }
}

/// A sibling name for the first step of a case-only rename: visible (no leading dot), keeps the
/// extension of a file, fits the 255 byte name limit.
pub fn intermediate_name(fs: &dyn FileRenameFs, old: &Path, counter: u64) -> io::Result<String> {
    let name = old
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("invalid source name"))?;
    let is_directory = fs.symlink_metadata(old)?.is_dir();
    let (stem, extension) = if is_directory {
        (name, String::new())
    } else {
        (
            old.file_stem().and_then(|s| s.to_str()).unwrap_or(name),
            old.extension()
                .and_then(|s| s.to_str())
                .map(|ext| format!(".{ext}"))
                .unwrap_or_default(),
        )
    };
    let suffix = format!(
        ".3mf-rename-tmp-{}-{counter}{extension}",
        std::process::id()
    );
    let budget = 255usize
        .checked_sub(suffix.len())
        .filter(|budget| *budget > 0)
        .ok_or_else(|| io::Error::other("extension too long for intermediate name"))?;
    let stem = stem.trim_start_matches('.');
    let mut end = stem.len().min(budget);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = if end == 0 { "_" } else { &stem[..end] };
    Ok(format!("{prefix}{suffix}"))
}

/// Renames a single file inside its directory without ever replacing an existing
/// entry: the collision check alone leaves a window in which another program could
/// create the target, and `std::fs::rename` would then overwrite it on Linux and
/// macOS. `move_file` links first, which fails with `AlreadyExists` instead.
/// Case-only renames and symlinks keep `rename_on_disk`: a case-only target is the
/// file itself on a case-insensitive volume (a link would be refused), and a link
/// to a symlink would not move the symlink.
pub fn rename_file_on_disk(fs: &dyn FileRenameFs, old: &Path, new: &Path) -> io::Result<()> {
    if target_collides(fs, old, new)? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "rename target exists",
        ));
    }
    let is_symlink = fs
        .symlink_metadata(old)
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_case_only(old, new) || is_symlink {
        return rename_on_disk(fs, old, new);
    }
    crate::import::rename::race_point("before-file-rename", new);
    fs.move_file(old, new)
}

/// Renames a file or folder in its directory (the target must not exist, except as the same
/// entry under another spelling).
pub fn rename_on_disk(fs: &dyn FileRenameFs, old: &Path, new: &Path) -> io::Result<()> {
    rename_with(fs, old, new, |from, to| fs.rename(from, to))
}

/// `rename_on_disk` with the rename step given by the caller (tests count and fail steps).
pub fn rename_with(
    fs: &dyn FileRenameFs,
    old: &Path,
    new: &Path,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    if target_collides(fs, old, new)? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "rename target exists",
        ));
    }
    if !is_case_only(old, new) {
        return rename(old, new);
    }
    // A free destination permits one atomic rename, even for case-only changes.
    match fs.symlink_metadata(new) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return rename(old, new),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    rename_via_intermediate(fs, old, new, rename)
}

/// The two-step rename of a case-only change on a case-insensitive volume: old -> intermediate
/// -> new. A failing second step puts the file back; if that fails too, the error names the
/// intermediate file so nothing is lost.
pub fn rename_via_intermediate(
    fs: &dyn FileRenameFs,
    old: &Path,
    new: &Path,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let parent = old
        .parent()
        .ok_or_else(|| io::Error::other("missing parent"))?;
    // A sibling keeps both rename steps on the same filesystem. Check with
    // symlink_metadata so dangling links cannot be used as intermediate names.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let intermediate = loop {
        let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let candidate = parent.join(intermediate_name(fs, old, counter)?);
        match fs.symlink_metadata(&candidate) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => break candidate,
            Err(error) => return Err(error),
            Ok(_) => continue,
        }
    };
    rename(old, &intermediate)?;
    // The source no longer aliases the destination: every existing target
    // now belongs to somebody else, including a dangling symlink.
    let second = match fs.symlink_metadata(new) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => rename(&intermediate, new),
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "rename target exists",
        )),
    };
    if let Err(error) = second {
        let rollback = match fs.symlink_metadata(old) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => rename(&intermediate, old),
            Err(e) => Err(e),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "rollback target exists",
            )),
        };
        if let Err(rollback) = rollback {
            return Err(io::Error::other(format!(
                "Umbenennung fehlgeschlagen ({error}); Rollback fehlgeschlagen ({rollback}); Daten liegen unter {}",
                intermediate.display()
            )));
        }
        return Err(error);
    }
    Ok(())
}

/// Why [`rename_reversible`] stopped. Everything done before is undone when this is returned;
/// the host decides how each kind is worded and logged.
#[derive(Debug)]
pub enum RenameFlowError {
    /// The rename on disk failed (`AlreadyExists`: the target appeared after the check).
    Disk(io::Error),
    /// The companion files could not follow; the rename was put back.
    Companion(ImportError),
    /// A step failed and the rename could not be put back; the text names where the file is.
    Combined(String),
    /// The companions could not follow and the rename could not be put back either. `text` names
    /// where the file is; `companion` is the original error, which the host logs on its own.
    CompanionAndRollback {
        companion: ImportError,
        text: String,
    },
    /// The host's commit failed; the rename and the companions were put back.
    Commit(String),
}

/// Renames the model file `old` -> `new`, carries its companion files, and calls `commit` (the
/// host's catalog update, exactly once, after the files moved). A failing step undoes the earlier
/// ones; a failing undo is reported in [`RenameFlowError::Combined`] with the place of the file.
#[allow(clippy::too_many_arguments)]
pub fn rename_reversible(
    conn: &Connection,
    fs: &dyn FileRenameFs,
    companion_fs: &dyn CompanionFs,
    file_id: i64,
    old: &Path,
    new: &Path,
    case_insensitive: bool,
    commit: &mut dyn FnMut() -> Result<(), String>,
) -> Result<(), RenameFlowError> {
    rename_file_on_disk(fs, old, new).map_err(RenameFlowError::Disk)?;
    // The model's companion files follow into the folder named after the new name.
    let carried = match companion_actions::carry(
        companion_fs,
        conn,
        file_id,
        old,
        new,
        case_insensitive,
    ) {
        Ok(carried) => carried,
        Err(error) => {
            if let Err(rollback_err) = rename_file_on_disk(fs, new, old) {
                let text = format!(
                    "Begleitdateien konnten nicht mitgenommen werden ({error}) UND Rollback der Datei-Umbenennung fehlgeschlagen ({rollback_err}) - Datei heisst jetzt {}",
                    new.display()
                );
                return Err(RenameFlowError::CompanionAndRollback {
                    companion: error,
                    text,
                });
            }
            return Err(RenameFlowError::Companion(error));
        }
    };
    if let Err(db_err) = commit() {
        carried.undo(companion_fs, conn);
        // Undo the rename so file system and DB don't drift apart.
        if let Err(rollback_err) = rename_file_on_disk(fs, new, old) {
            return Err(RenameFlowError::Combined(format!(
                "DB-Update fehlgeschlagen ({db_err}) UND Rollback der Datei-Umbenennung fehlgeschlagen ({rollback_err}) - Datei heisst jetzt {}, DB verweist weiter auf {}",
                new.display(),
                old.display()
            )));
        }
        return Err(RenameFlowError::Commit(db_err));
    }
    carried.finish(companion_fs);
    log::debug!(target: "datei", "umbenannt: {} -> {}", old.display(), new.display());
    Ok(())
}

/// The error of [`rename_file`]. `first` is an earlier error that the host logs before `error`
/// (the companion error when putting the file back failed as well).
#[derive(Debug, PartialEq)]
pub struct RenameFileError {
    pub error: ImportError,
    pub first: Option<ImportError>,
}

impl From<ImportError> for RenameFileError {
    fn from(error: ImportError) -> Self {
        Self { error, first: None }
    }
}

/// Core logic of `rename_file`: renames a real file on disk (same directory, never replacing a
/// file) and updates `name`/`path` in the catalog; the companion files follow.
pub fn rename_file(
    conn: &Connection,
    fs: &dyn FileRenameFs,
    companion_fs: &dyn CompanionFs,
    id: i64,
    new_name: &str,
    sensitive_dirs: &[PathBuf],
    case_insensitive: bool,
) -> Result<(), RenameFileError> {
    validate_name(new_name, true, NameKind::File)?;
    let file = db::get_file(conn, id)
        .map_err(|e| ImportError::from(e.to_string()))?
        .ok_or_else(|| ImportError::from("file not found"))?;
    if file.deleted_at.is_some() {
        return Err(ImportError::coded(ErrorCode::FileInTrash).into());
    }

    let old_path = PathBuf::from(&file.path);
    let new_path = old_path.with_file_name(new_name);
    reject_if_sensitive_path(&old_path, sensitive_dirs)?;
    reject_if_sensitive_path(&new_path, sensitive_dirs)?;

    if new_path == old_path {
        return Ok(());
    }
    if target_collides(fs, &old_path, &new_path).map_err(|e| ImportError::from(e.to_string()))? {
        return Err(
            ImportError::coded_with(ErrorCode::FileTargetExists, [new_path.display()]).into(),
        );
    }
    let mut commit = || {
        db::rename_file(conn, id, new_name, &new_path.to_string_lossy()).map_err(|e| e.to_string())
    };
    rename_reversible(
        conn,
        fs,
        companion_fs,
        id,
        &old_path,
        &new_path,
        case_insensitive,
        &mut commit,
    )
    .map_err(|error| match error {
        // Created by someone else after the check above; reported like the early collision.
        RenameFlowError::Disk(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            ImportError::coded_with(ErrorCode::FileTargetExists, [new_path.display()]).into()
        }
        RenameFlowError::Disk(e) if e.kind() == io::ErrorKind::NotFound => {
            match crate::root_guard::check_missing_file(conn, id, &old_path) {
                Ok(()) => ImportError::coded_with(
                    ErrorCode::FileMissingOnDisk,
                    [old_path.display()],
                )
                .into(),
                Err(e) => e.into(),
            }
        }
        RenameFlowError::Disk(e) => match crate::import::placement::as_move_incomplete(&e) {
            Some(incomplete) => ImportError::coded_with(
                ErrorCode::MoveIncomplete,
                [incomplete.from.display(), incomplete.to.display()],
            )
            .into(),
            None => ImportError::from(e.to_string()).into(),
        },
        RenameFlowError::Companion(error) => error.into(),
        RenameFlowError::CompanionAndRollback { companion, text } => RenameFileError {
            error: text.into(),
            first: Some(companion),
        },
        RenameFlowError::Combined(text) | RenameFlowError::Commit(text) => {
            ImportError::from(text).into()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion_actions::{add_companion, StdCompanionFs};
    use crate::import::ImportResult;
    use crate::unique_test_dir;
    use std::cell::{Cell, RefCell};
    use std::io::ErrorKind::PermissionDenied;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    /// Real files in a temp dir; the n-th call of one operation fails, and a case-insensitive
    /// volume can be simulated (a missing name that matches a sibling in lower case "exists").
    #[derive(Default)]
    struct FakeFs {
        faults: Vec<(&'static str, usize, io::ErrorKind)>,
        seen: RefCell<Vec<(&'static str, usize)>>,
        calls: RefCell<Vec<String>>,
        insensitive: bool,
        renames: Cell<usize>,
    }

    impl FakeFs {
        fn fail(mut self, op: &'static str, nth: usize) -> Self {
            self.faults.push((op, nth, PermissionDenied));
            self
        }
        fn insensitive(mut self) -> Self {
            self.insensitive = true;
            self
        }
        fn enter(&self, op: &'static str, path: &Path) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(format!("{op} {}", path.display()));
            let mut seen = self.seen.borrow_mut();
            let n = match seen.iter_mut().find(|s| s.0 == op) {
                Some(s) => {
                    s.1 += 1;
                    s.1
                }
                None => {
                    seen.push((op, 1));
                    1
                }
            };
            match self.faults.iter().find(|f| f.0 == op && f.1 == n) {
                Some(f) => Err(io::Error::new(f.2, format!("injected {op} #{n}"))),
                None => Ok(()),
            }
        }
        fn twin(&self, path: &Path) -> Option<PathBuf> {
            let lower = path.file_name()?.to_str()?.to_lowercase();
            std::fs::read_dir(path.parent()?)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    self.insensitive
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.to_lowercase() == lower)
                })
        }
    }

    impl FileRenameFs for FakeFs {
        fn symlink_metadata(&self, path: &Path) -> io::Result<Metadata> {
            self.enter("symlink_metadata", path)?;
            match std::fs::symlink_metadata(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => match self.twin(path) {
                    Some(twin) => std::fs::symlink_metadata(twin),
                    None => Err(e),
                },
                other => other,
            }
        }
        fn read_dir_names(&self, dir: &Path) -> io::Result<Vec<OsString>> {
            self.enter("read_dir_names", dir)?;
            StdFileRenameFs.read_dir_names(dir)
        }
        fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
            self.enter("canonicalize", path)?;
            StdFileRenameFs.canonicalize(path)
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.renames.set(self.renames.get() + 1);
            self.enter("rename", from)?;
            StdFileRenameFs.rename(from, to)
        }
        fn move_file(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.enter("move_file", from)?;
            StdFileRenameFs.move_file(from, to)
        }
    }

    struct Fx {
        base: PathBuf,
        root: PathBuf,
        conn: Connection,
        folder: i64,
    }

    impl Drop for Fx {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    impl Fx {
        fn new(tag: &str) -> Self {
            let base = unique_test_dir(&format!("p4_core_{tag}"));
            let base = base.canonicalize().unwrap_or(base);
            let root = base.join("catalog");
            std::fs::create_dir_all(&root).unwrap();
            let conn = db::connect_in_memory().unwrap();
            let folder =
                db::insert_folder_with_parent(&conn, "catalog", None, &root.to_string_lossy())
                    .unwrap();
            Self {
                base,
                root,
                conn,
                folder,
            }
        }
        fn model(&self, name: &str) -> (i64, PathBuf) {
            let path = self.root.join(name);
            std::fs::write(&path, b"model").unwrap();
            (
                db::test_insert_minimal_file(
                    &self.conn,
                    &path.to_string_lossy(),
                    Some(self.folder),
                )
                .unwrap(),
                path,
            )
        }
        fn companion(&self, model: i64, name: &str) {
            let source = self.base.join(name);
            std::fs::write(&source, PNG).unwrap();
            add_companion(&self.conn, &StdCompanionFs, model, &source, &[]).unwrap();
        }
        fn rename(
            &self,
            fs: &dyn FileRenameFs,
            id: i64,
            name: &str,
            case_insensitive: bool,
        ) -> ImportResult<()> {
            rename_file(
                &self.conn,
                fs,
                &StdCompanionFs,
                id,
                name,
                &[],
                case_insensitive,
            )
            .map_err(|e| e.error)
        }
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.root)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
        fn row(&self, id: i64) -> (String, String) {
            let f = db::get_file(&self.conn, id).unwrap().unwrap();
            (f.name, f.path)
        }
    }

    #[test]
    fn rename_on_a_disconnected_drive_reports_the_drive() {
        let fx = Fx::new("offline");
        let (id, _) = fx.model("Foo.3mf");
        std::fs::rename(&fx.root, fx.base.join("offline-root")).unwrap();
        assert_eq!(
            fx.rename(&StdFileRenameFs, id, "Bar.3mf", false)
                .unwrap_err()
                .message,
            "storageOffline"
        );
    }

    #[test]
    fn rename_in_a_deleted_subfolder_reports_the_missing_file() {
        let fx = Fx::new("gone-subfolder");
        fx.model("stays.3mf");
        std::fs::create_dir(fx.root.join("sub")).unwrap();
        let (id, path) = fx.model("sub/Foo.3mf");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        let err = fx.rename(&StdFileRenameFs, id, "Bar.3mf", false).unwrap_err();
        assert_eq!(err.message, "fileMissingOnDisk");
    }

    #[test]
    fn renames_the_file_and_the_row_and_carries_the_companions() {
        let fx = Fx::new("plain");
        let (id, old) = fx.model("Foo.3mf");
        fx.companion(id, "a.png");
        fx.rename(&StdFileRenameFs, id, "Bar.3mf", false).unwrap();
        assert_eq!(fx.names(), ["Bar.3mf", "Bar_extras"]);
        assert_eq!(
            fx.row(id),
            (
                "Bar.3mf".to_string(),
                fx.root.join("Bar.3mf").to_string_lossy().into_owned()
            )
        );
        let rows = db::companions::list_active_companions(&fx.conn, id).unwrap();
        assert_eq!(
            rows[0].path,
            fx.root.join("Bar_extras/a.png").to_string_lossy()
        );
        assert!(!old.exists());
    }

    #[test]
    fn refuses_what_the_checks_refuse_and_changes_nothing() {
        let fx = Fx::new("checks");
        let (id, _) = fx.model("a.3mf");
        fx.model("taken.3mf");
        std::fs::create_dir(fx.root.join("adir.3mf")).unwrap();
        let code = |e: ImportError| (e.message, e.params);
        assert_eq!(
            code(
                fx.rename(&StdFileRenameFs, id, "a/b.3mf", false)
                    .unwrap_err()
            ),
            ("fileNameForbiddenChar".to_string(), vec!["/".to_string()])
        );
        assert_eq!(
            fx.rename(&StdFileRenameFs, 999, "x.3mf", false)
                .unwrap_err()
                .message,
            "file not found"
        );
        assert_eq!(fx.rename(&StdFileRenameFs, id, "a.3mf", false), Ok(()));
        for name in ["taken.3mf", "adir.3mf"] {
            let e = fx.rename(&StdFileRenameFs, id, name, false).unwrap_err();
            assert_eq!((e.message.as_str(), e.expected), ("fileTargetExists", true));
            assert_eq!(e.params, [fx.root.join(name).display().to_string()]);
        }
        let trashed = db::soft_delete_file(&fx.conn, id, Some("x"), "2026-01-01T00:00:00Z");
        trashed.unwrap();
        assert_eq!(
            fx.rename(&StdFileRenameFs, id, "c.3mf", false)
                .unwrap_err()
                .message,
            "fileInTrash"
        );
        assert_eq!(fx.names(), ["a.3mf", "adir.3mf", "taken.3mf"]);
    }

    #[test]
    fn a_target_that_appears_after_the_check_is_reported_as_taken() {
        let fx = Fx::new("race");
        let (id, old) = fx.model("a.3mf");
        // The hard link of the move finds the name taken (the check ran before).
        struct Racing(PathBuf);
        impl FileRenameFs for Racing {
            fn symlink_metadata(&self, path: &Path) -> io::Result<Metadata> {
                StdFileRenameFs.symlink_metadata(path)
            }
            fn read_dir_names(&self, dir: &Path) -> io::Result<Vec<OsString>> {
                StdFileRenameFs.read_dir_names(dir)
            }
            fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
                StdFileRenameFs.canonicalize(path)
            }
            fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
                StdFileRenameFs.rename(from, to)
            }
            fn move_file(&self, _from: &Path, to: &Path) -> io::Result<()> {
                std::fs::write(&self.0, b"someone else").unwrap();
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{}", to.display()),
                ))
            }
        }
        let e = fx
            .rename(&Racing(fx.root.join("b.3mf")), id, "b.3mf", false)
            .unwrap_err();
        assert_eq!((e.message.as_str(), e.expected), ("fileTargetExists", true));
        assert!(old.exists());
        assert_eq!(fx.row(id).0, "a.3mf");
    }

    #[test]
    fn a_blocked_companion_folder_puts_the_file_back() {
        let fx = Fx::new("blocked");
        let (id, old) = fx.model("Foo.3mf");
        fx.companion(id, "a.png");
        std::fs::write(fx.root.join("Bar_extras"), b"a file").unwrap();
        let e = fx
            .rename(&StdFileRenameFs, id, "Bar.3mf", false)
            .unwrap_err();
        assert_eq!(e.message, "companionTargetFolderBlocked");
        assert!(old.exists() && !fx.root.join("Bar.3mf").exists());
        assert_eq!(fx.row(id).0, "Foo.3mf");
    }

    #[test]
    fn a_blocked_companion_folder_and_a_failed_way_back_keep_the_companion_error() {
        let fx = Fx::new("blocked_lost");
        let (id, old) = fx.model("Foo.3mf");
        fx.companion(id, "a.png");
        std::fs::write(fx.root.join("Bar_extras"), b"a file").unwrap();
        let fs = FakeFs::default().fail("move_file", 2);
        let e = rename_file(&fx.conn, &fs, &StdCompanionFs, id, "Bar.3mf", &[], false).unwrap_err();
        let first = e.first.expect("the companion error is kept");
        assert_eq!(
            (first.message.as_str(), first.expected),
            ("companionTargetFolderBlocked", true)
        );
        assert!(e.error.message.starts_with("Begleitdateien konnten nicht mitgenommen werden (companionTargetFolderBlocked) UND Rollback der Datei-Umbenennung fehlgeschlagen (injected move_file #2) - Datei heisst jetzt "), "{}", e.error.message);
        assert!(!e.error.expected && !old.exists());
    }

    #[test]
    fn a_failing_commit_puts_files_and_companions_back_and_reports_a_failed_way_back() {
        let fx = Fx::new("commit");
        let (id, old) = fx.model("Foo.3mf");
        fx.companion(id, "a.png");
        let new = fx.root.join("Bar.3mf");
        let calls = Cell::new(0);
        let mut commit = || {
            calls.set(calls.get() + 1);
            Err("simulated".to_string())
        };
        let r = rename_reversible(
            &fx.conn,
            &StdFileRenameFs,
            &StdCompanionFs,
            id,
            &old,
            &new,
            false,
            &mut commit,
        );
        assert!(
            matches!(r, Err(RenameFlowError::Commit(ref t)) if t == "simulated"),
            "{r:?}"
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(fx.names(), ["Foo.3mf", "Foo_extras"]);
        let rows = db::companions::list_active_companions(&fx.conn, id).unwrap();
        assert_eq!(
            rows[0].path,
            fx.root.join("Foo_extras/a.png").to_string_lossy()
        );
        // The way back of the file is locked too: the text says where the file is now.
        let fs = FakeFs::default().fail("move_file", 2);
        let mut commit = || Err("simulated".to_string());
        let r = rename_reversible(
            &fx.conn,
            &fs,
            &StdCompanionFs,
            id,
            &old,
            &new,
            false,
            &mut commit,
        );
        let Err(RenameFlowError::Combined(text)) = r else {
            panic!("{r:?}")
        };
        assert!(text.starts_with("DB-Update fehlgeschlagen (simulated) UND Rollback der Datei-Umbenennung fehlgeschlagen (injected move_file #2)"), "{text}");
        assert!(
            text.ends_with(&format!(
                "Datei heisst jetzt {}, DB verweist weiter auf {}",
                new.display(),
                old.display()
            )),
            "{text}"
        );
        assert!(new.exists());
    }

    #[test]
    fn a_case_only_rename_goes_through_an_intermediate_name() {
        let fx = Fx::new("case");
        let (id, _) = fx.model("foo.3mf");
        fx.companion(id, "a.png");
        let fs = FakeFs::default().insensitive();
        fx.rename(&fs, id, "Foo.3mf", true).unwrap();
        assert_eq!(
            fs.renames.get(),
            2,
            "intermediate and target (the companion folder uses the companion fs)"
        );
        assert_eq!(fx.names(), ["Foo.3mf", "Foo_extras"]);
        assert_eq!(fx.row(id).0, "Foo.3mf");
    }

    #[test]
    fn a_locked_second_step_of_a_case_only_rename_restores_the_original() {
        let fx = Fx::new("second");
        let (id, _) = fx.model("two.3mf");
        let fs = FakeFs::default().insensitive().fail("rename", 2);
        let e = fx.rename(&fs, id, "Two.3mf", true).unwrap_err();
        assert!(e.message.starts_with("injected rename #2"), "{}", e.message);
        assert_eq!(fx.names(), ["two.3mf"]);
        assert_eq!(fx.row(id).0, "two.3mf");
        assert_eq!(
            fs.renames.get(),
            3,
            "intermediate, failed second step, way back"
        );
    }

    #[test]
    fn a_failed_way_back_leaves_the_intermediate_file_and_names_it() {
        let fx = Fx::new("lost");
        let (id, _) = fx.model("three.3mf");
        let fs = FakeFs::default()
            .insensitive()
            .fail("rename", 2)
            .fail("rename", 3);
        let e = fx.rename(&fs, id, "Three.3mf", true).unwrap_err();
        assert!(e.message.starts_with("Umbenennung fehlgeschlagen (injected rename #2); Rollback fehlgeschlagen (injected rename #3); Daten liegen unter "), "{}", e.message);
        let names = fx.names();
        assert_eq!(names.len(), 1);
        assert!(
            names[0].contains(".3mf-rename-tmp-") && names[0].ends_with(".3mf"),
            "{names:?}"
        );
        assert!(
            e.message
                .ends_with(&fx.root.join(&names[0]).display().to_string()),
            "{}",
            e.message
        );
    }

    #[test]
    fn a_distinct_entry_with_the_other_case_is_a_collision_and_two_spellings_are_not() {
        let fx = Fx::new("distinct");
        let (a, a_path) = fx.model("Other.3mf");
        fx.model("other-name.3mf");
        let fs = FakeFs::default().insensitive();
        assert!(target_collides(&fs, &a_path, &fx.root.join("other-name.3mf")).unwrap());
        // `A.3mf` vs `a.3mf` is the same entry on the simulated volume.
        assert!(!target_collides(&fs, &a_path, &fx.root.join("other.3mf")).unwrap());
        assert!(is_case_only(&a_path, &fx.root.join("other.3mf")));
        assert!(!is_case_only(&a_path, &fx.root.join("other-name.3mf")));
        assert!(fx.rename(&fs, a, "other-name.3mf", true).is_err());
    }

    #[test]
    fn an_unreadable_directory_fails_the_collision_check() {
        let fx = Fx::new("readdir");
        let (id, _) = fx.model("list.3mf");
        let fs = FakeFs::default().insensitive().fail("read_dir_names", 1);
        let e = fx.rename(&fs, id, "List.3mf", true).unwrap_err();
        assert!(
            e.message.starts_with("injected read_dir_names #1"),
            "{}",
            e.message
        );
        assert_eq!(fx.names(), ["list.3mf"]);
    }

    /// Runs `body` with a hook that, at the n-th `rename_no_replace` call (1-based), runs `act`
    /// with the target of that call: the foreign program that wins the race.
    struct ClearHook;
    impl Drop for ClearHook {
        fn drop(&mut self) {
            crate::import::rename::set_race_hook(None);
        }
    }

    fn with_race(nth: usize, act: impl Fn(&Path) + 'static, body: impl FnOnce()) {
        let _clear = ClearHook;
        let calls = std::rc::Rc::new(std::cell::Cell::new(0usize));
        crate::import::rename::set_race_hook(Some(Box::new(move |stage, path| {
            if stage == "before-rename-step" {
                calls.set(calls.get() + 1);
                if calls.get() == nth {
                    act(path);
                }
            }
        })));
        body();
    }

    #[test]
    fn a_folder_target_created_after_the_check_is_not_replaced() {
        // An empty folder is what a plain rename would replace silently.
        let fx = Fx::new("race_dir");
        let (old, new) = (fx.root.join("a"), fx.root.join("b"));
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("keep.txt"), b"mine").unwrap();
        with_race(1, |to| std::fs::create_dir(to).unwrap(), || {
            let e = rename_on_disk(&StdFileRenameFs, &old, &new).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        });
        assert_eq!(std::fs::read(old.join("keep.txt")).unwrap(), b"mine");
        assert!(new.is_dir() && std::fs::read_dir(&new).unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_target_created_after_the_check_is_not_replaced() {
        let fx = Fx::new("race_link");
        let (old, new) = (fx.root.join("l.3mf"), fx.root.join("m.3mf"));
        std::os::unix::fs::symlink("elsewhere", &old).unwrap();
        with_race(1, |to| std::fs::write(to, b"someone else").unwrap(), || {
            let e = rename_file_on_disk(&StdFileRenameFs, &old, &new).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        });
        assert!(old.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&new).unwrap(), b"someone else");
    }

    #[test]
    fn a_companion_rename_never_replaces() {
        let fx = Fx::new("race_comp");
        let (old, new) = (fx.root.join("x"), fx.root.join("y"));
        std::fs::create_dir(&old).unwrap();
        with_race(1, |to| std::fs::create_dir(to).unwrap(), || {
            let e = StdCompanionFs.rename(&old, &new).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        });
        assert!(old.is_dir() && new.is_dir());
    }

    #[test]
    fn the_intermediate_name_taken_in_the_race_keeps_the_file_in_place() {
        let fx = Fx::new("race_inter1");
        let (_, old) = fx.model("Foo.3mf");
        let new = fx.root.join("foo.3mf");
        let taken = std::rc::Rc::new(std::cell::RefCell::new(PathBuf::new()));
        let seen = taken.clone();
        with_race(1, move |to| { std::fs::write(to, b"someone else").unwrap(); *seen.borrow_mut() = to.to_path_buf(); }, || {
            let e = rename_via_intermediate(&StdFileRenameFs, &old, &new, |f, t| StdFileRenameFs.rename(f, t)).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        });
        assert_eq!(std::fs::read(&old).unwrap(), b"model");
        assert_eq!(std::fs::read(&*taken.borrow()).unwrap(), b"someone else");
        // Exact spelling: on a case-insensitive volume `new.exists()` would find `old`.
        assert!(!fx.names().contains(&"foo.3mf".to_string()), "{:?}", fx.names());
    }

    #[test]
    fn a_target_taken_in_the_second_step_puts_the_file_back_untouched() {
        let fx = Fx::new("race_inter2");
        let (_, old) = fx.model("Foo.3mf");
        let new = fx.root.join("foo.3mf");
        // On a case-insensitive volume (macOS, Windows) the foreign file takes the old name too,
        // so the way back is impossible; the data must then stay in the intermediate file.
        let insensitive = new.exists();
        with_race(2, |to| std::fs::write(to, b"someone else").unwrap(), || {
            let e = rename_via_intermediate(&StdFileRenameFs, &old, &new, |f, t| StdFileRenameFs.rename(f, t)).unwrap_err();
            if insensitive {
                assert!(e.to_string().contains("Rollback fehlgeschlagen"), "{e}");
            } else {
                assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
            }
        });
        if insensitive {
            assert_eq!(std::fs::read(&new).unwrap(), b"someone else");
            let kept: Vec<_> = fx.names().into_iter().filter(|n| n.contains(".3mf-rename-tmp-")).collect();
            assert_eq!(kept.len(), 1, "{:?}", fx.names());
            assert_eq!(std::fs::read(fx.root.join(&kept[0])).unwrap(), b"model");
        } else {
            assert_eq!(std::fs::read(&old).unwrap(), b"model");
            assert_eq!(std::fs::read(&new).unwrap(), b"someone else");
            assert_eq!(fx.names(), ["Foo.3mf", "foo.3mf"], "no intermediate file is left behind");
        }
    }

    #[test]
    fn a_way_back_taken_in_the_race_names_the_intermediate_file() {
        let fx = Fx::new("race_inter3");
        let (_, old) = fx.model("Foo.3mf");
        let new = fx.root.join("foo.3mf");
        // From step 2 on a foreign file appears at every target: step 2 fails, and the
        // rollback then finds the old name taken.
        let second = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = second.clone();
        crate::import::rename::set_race_hook(Some(Box::new(move |stage, path| {
            if stage != "before-rename-step" { return; }
            counter.set(counter.get() + 1);
            if counter.get() >= 2 {
                let _ = std::fs::write(path, b"someone else");
            }
        })));
        let _clear = ClearHook;
        let e = rename_via_intermediate(&StdFileRenameFs, &old, &new, |f, t| StdFileRenameFs.rename(f, t)).unwrap_err();
        assert!(e.to_string().contains("Rollback fehlgeschlagen"), "{e}");
        assert_eq!(std::fs::read(&old).unwrap(), b"someone else", "the foreign file at the old name stays");
        assert_eq!(std::fs::read(&new).unwrap(), b"someone else");
        let kept: Vec<_> = fx.names().into_iter().filter(|n| n.contains(".3mf-rename-tmp-")).collect();
        assert_eq!(kept.len(), 1, "the data stays in the intermediate file: {:?}", fx.names());
        assert_eq!(std::fs::read(fx.root.join(&kept[0])).unwrap(), b"model");
    }

    #[test]
    fn rename_no_replace_fallback_never_replaces_either() {
        let fx = Fx::new("fallback");
        let (_, old) = fx.model("one.3mf");
        let taken = fx.root.join("two.3mf");
        std::fs::write(&taken, b"other").unwrap();
        let e = rename_no_replace_fallback(&old, &taken).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&taken).unwrap(), b"other");
        let free = fx.root.join("three.3mf");
        rename_no_replace_fallback(&old, &free).unwrap();
        assert!(!old.exists() && free.exists());
    }

    #[test]
    fn a_case_only_rename_of_the_same_entry_works_and_a_distinct_spelling_is_not_replaced() {
        let fx = Fx::new("same_entry");
        let (old, other) = (fx.root.join("x"), fx.root.join("X"));
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("keep.txt"), b"mine").unwrap();
        let insensitive = other.exists();
        // The companion folder case (`foo_extras` -> `Foo_extras`): on a case-insensitive volume
        // the new spelling is the folder itself and must not count as taken.
        rename_no_replace(&old, &other).unwrap();
        assert_eq!(fx.names(), ["X"]);
        assert_eq!(std::fs::read(other.join("keep.txt")).unwrap(), b"mine");
        if !insensitive {
            // A distinct `x` next to `X`: the rename back is refused, both stay as they are.
            std::fs::create_dir(&old).unwrap();
            let e = rename_no_replace(&other, &old).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fx.names(), ["X", "x"]);
            assert_eq!(std::fs::read(other.join("keep.txt")).unwrap(), b"mine");
            assert!(std::fs::read_dir(&old).unwrap().next().is_none());
        }
    }

    /// A case-only rename has no "same entry, so replace" shortcut. Whatever appears under
    /// the new spelling while the rename runs (a hard-link alias of the source on a case-sensitive
    /// volume, or a foreign file) is never replaced.
    #[test]
    fn a_case_only_rename_never_replaces_an_alias_or_a_foreign_file_that_appears_meanwhile() {
        for (tag, nth) in [("alias", 1), ("foreign", 2)] {
            let fx = Fx::new(&format!("case_race_{tag}"));
            let (_, old) = fx.model("foo.3mf");
            let new = fx.root.join("Foo.3mf");
            let insensitive = new.exists();
            let (source, target) = (old.clone(), new.clone());
            // Step 1 (nth 1) moves `foo.3mf` to the intermediate name, step 2 (nth 2) moves it to
            // `Foo.3mf`. "alias": before step 1 another program makes `Foo.3mf` a hard link of
            // `foo.3mf` (same inode). "foreign": before step 2 a foreign file takes `Foo.3mf`.
            let result = std::rc::Rc::new(std::cell::RefCell::new(None));
            let out = result.clone();
            with_race(nth, move |_| {
                let made = if nth == 1 { std::fs::hard_link(&source, &target) } else { std::fs::write(&target, b"someone else") };
                *out.borrow_mut() = Some(made.is_ok());
            }, || {
                let r = rename_no_replace(&old, &new);
                if insensitive {
                    // The hard link cannot be made (the name is the file itself); the foreign
                    // write lands on the file under the only name it has left.
                    if tag == "alias" {
                        r.unwrap();
                    } else {
                        assert!(r.unwrap_err().to_string().contains("Rollback fehlgeschlagen"));
                    }
                } else {
                    assert_eq!(r.unwrap_err().kind(), io::ErrorKind::AlreadyExists, "{tag}");
                }
            });
            if insensitive {
                continue;
            }
            assert_eq!(*result.borrow(), Some(true), "{tag}: the racing entry was created");
            assert_eq!(fx.names(), ["Foo.3mf", "foo.3mf"], "{tag}: no intermediate file is left behind");
            assert_eq!(std::fs::read(&old).unwrap(), b"model", "{tag}");
            let expected: &[u8] = if tag == "alias" { b"model" } else { b"someone else" };
            assert_eq!(std::fs::read(&new).unwrap(), expected, "{tag}: the racing entry is untouched");
            #[cfg(unix)]
            if tag == "alias" {
                use std::os::unix::fs::MetadataExt;
                assert_eq!(std::fs::metadata(&new).unwrap().nlink(), 2, "the alias still links the original");
            }
        }
    }

    /// Runs `body` with a hook that runs `act` at the n-th step of the fallback (after its last
    /// check): the foreign program that takes the target name.
    fn with_fallback_race(nth: usize, act: impl Fn(&Path) + 'static, body: impl FnOnce()) {
        let _clear = ClearHook;
        let calls = std::rc::Rc::new(std::cell::Cell::new(0usize));
        crate::import::rename::set_race_hook(Some(Box::new(move |stage, path| {
            if stage == "before-fallback-step" {
                calls.set(calls.get() + 1);
                if calls.get() == nth {
                    act(path);
                }
            }
        })));
        body();
    }

    /// A target that appears right before the fallback acts is never replaced, whatever the
    /// source is; the source stays where it was.
    #[test]
    fn the_fallback_never_replaces_a_target_that_appears_meanwhile() {
        for kind in ["file", "folder", "symlink"] {
            for foreign in ["file", "empty folder"] {
                let fx = Fx::new(&format!("fallback_race_{kind}_{}", foreign.replace(' ', "_")));
                let old = fx.root.join("old");
                match kind {
                    "file" => std::fs::write(&old, b"model").unwrap(),
                    "folder" => {
                        std::fs::create_dir(&old).unwrap();
                        std::fs::write(old.join("inside"), b"model").unwrap();
                    }
                    #[cfg(unix)]
                    _ => std::os::unix::fs::symlink("elsewhere", &old).unwrap(),
                    #[cfg(not(unix))]
                    _ => continue,
                }
                let new = fx.root.join("new");
                let as_folder = foreign == "empty folder";
                with_fallback_race(1, move |path| {
                    if as_folder {
                        std::fs::create_dir(path).unwrap();
                    } else {
                        std::fs::write(path, b"someone else").unwrap();
                    }
                }, || {
                    assert!(rename_no_replace_fallback(&old, &new).is_err(), "{kind} over {foreign}");
                });
                if as_folder {
                    assert!(new.is_dir() && std::fs::read_dir(&new).unwrap().next().is_none(), "{kind} over {foreign}: the folder is untouched");
                } else {
                    assert_eq!(std::fs::read(&new).unwrap(), b"someone else", "{kind} over {foreign}");
                }
                assert!(std::fs::symlink_metadata(&old).is_ok(), "{kind} over {foreign}: the source stays");
            }
        }
    }

    #[test]
    #[cfg(unix)]
    fn directory_fallback_preserves_both_sides_except_a_racing_empty_directory() {
        for race in [false, true] {
            for kind in ["absent", "file", "link", "dangling", "empty", "full"] {
                let fx = Fx::new(&format!("dir_fallback_{race}_{kind}"));
                let (old, new) = (fx.root.join("old"), fx.root.join("new"));
                std::fs::create_dir(&old).unwrap();
                std::fs::write(old.join("inside"), b"model").unwrap();
                let create = move |path: &Path| match kind {
                    "absent" => {}
                    "file" => std::fs::write(path, b"foreign").unwrap(),
                    "link" => std::os::unix::fs::symlink("old", path).unwrap(),
                    "dangling" => std::os::unix::fs::symlink("missing", path).unwrap(),
                    _ => {
                        std::fs::create_dir(path).unwrap();
                        if kind == "full" {
                            std::fs::write(path.join("other"), b"foreign").unwrap();
                        }
                    }
                };
                let _clear = ClearHook;
                if race {
                    crate::import::rename::set_race_hook(Some(Box::new(move |stage, path| {
                        if stage == "before-fallback-dir-rename" {
                            create(path);
                        }
                    })));
                } else {
                    create(&new);
                }
                let result = rename_no_replace_fallback(&old, &new);
                if kind == "absent" || (race && kind == "empty") {
                    result.unwrap();
                    assert!(!old.exists());
                    assert_eq!(std::fs::read(new.join("inside")).unwrap(), b"model");
                    continue;
                }
                let error = result.unwrap_err();
                if !race {
                    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
                }
                assert_eq!(std::fs::read(old.join("inside")).unwrap(), b"model");
                match kind {
                    "file" => assert_eq!(std::fs::read(new).unwrap(), b"foreign"),
                    "full" => assert_eq!(std::fs::read(new.join("other")).unwrap(), b"foreign"),
                    "empty" => assert_eq!(std::fs::read_dir(new).unwrap().count(), 0),
                    "link" => assert_eq!(std::fs::read_link(new).unwrap(), Path::new("old")),
                    _ => assert_eq!(std::fs::read_link(new).unwrap(), Path::new("missing")),
                }
            }
        }
    }

    #[cfg(not(unix))]
    #[test]
    fn the_fallback_refuses_a_folder_instead_of_risking_a_replacement() {
        let fx = Fx::new("fallback_folder");
        let old = fx.root.join("old");
        std::fs::create_dir(&old).unwrap();
        let e = rename_no_replace_fallback(&old, &fx.root.join("new")).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Unsupported);
        assert_eq!(fx.names(), ["old"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_fallback_moves_a_symlink_without_following_it() {
        let fx = Fx::new("fallback_symlink");
        let (old, new) = (fx.root.join("old"), fx.root.join("new"));
        std::os::unix::fs::symlink("target-of-the-link", &old).unwrap();
        rename_no_replace_fallback(&old, &new).unwrap();
        assert!(std::fs::symlink_metadata(&old).is_err());
        assert_eq!(std::fs::read_link(&new).unwrap(), Path::new("target-of-the-link"));
    }

    /// The fallback as the rename step of a case-only change: a foreign entry that takes the new
    /// name before step 2, or also the old name so that the rollback cannot put the file back, is
    /// never replaced and the data stays reachable.
    #[test]
    fn intermediate_and_rollback_targets_are_not_replaced_by_the_fallback() {
        for take_old_name_too in [false, true] {
            let fx = Fx::new(&format!("fallback_intermediate_{take_old_name_too}"));
            let (_, old) = fx.model("foo.3mf");
            let new = fx.root.join("Foo.3mf");
            // On a case-insensitive volume both spellings are one entry: the foreign file then
            // also holds the old name, so the rollback cannot put the model back either.
            let same_entry = new.exists();
            let old_name = old.clone();
            // Call 1 moves `foo.3mf` to the intermediate name, call 2 is the step onto `Foo.3mf`.
            with_fallback_race(2, move |path| {
                std::fs::write(path, b"someone else").unwrap();
                if take_old_name_too {
                    std::fs::write(&old_name, b"someone else").unwrap();
                }
            }, || {
                assert!(rename_via_intermediate(&StdFileRenameFs, &old, &new, rename_no_replace_fallback).is_err());
            });
            assert_eq!(std::fs::read(&new).unwrap(), b"someone else", "the foreign new name stays");
            if take_old_name_too || same_entry {
                assert_eq!(std::fs::read(&old).unwrap(), b"someone else", "the foreign old name stays");
                let kept: Vec<_> = fx.names().into_iter().filter(|n| n.contains(".3mf-rename-tmp-")).collect();
                assert_eq!(kept.len(), 1, "{:?}", fx.names());
                assert_eq!(std::fs::read(fx.root.join(&kept[0])).unwrap(), b"model");
            } else {
                assert_eq!(std::fs::read(&old).unwrap(), b"model", "the file is put back");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_source_removal_keeps_the_new_name_and_reports_an_incomplete_move() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            return; // root ignores directory permissions
        }
        let fx = Fx::new("fallback_incomplete");
        let src_dir = fx.root.join("src");
        std::fs::create_dir(&src_dir).unwrap();
        let old = src_dir.join("old.3mf");
        std::fs::write(&old, b"model").unwrap();
        let new = fx.root.join("new.3mf");
        // A read-only folder forbids unlinking the source but not linking it.
        std::fs::set_permissions(&src_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = rename_no_replace_fallback(&old, &new);
        std::fs::set_permissions(&src_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = result.unwrap_err();
        let incomplete = crate::import::placement::as_move_incomplete(&error).expect("reported as incomplete");
        assert_eq!((incomplete.from.as_path(), incomplete.to.as_path()), (old.as_path(), new.as_path()));
        assert_eq!(std::fs::read(&new).unwrap(), b"model");
        assert_eq!(std::fs::read(&old).unwrap(), b"model");
    }
}
