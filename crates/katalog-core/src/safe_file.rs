//! Reading files whose paths come from untrusted places (catalog backups,
//! imports): only regular files, and never more than a fixed budget. A path
//! like `/dev/zero` would otherwise be read forever, and a FIFO would block
//! already when it is opened.

use std::fs::File;
use std::io::{Error, ErrorKind, Read};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Durability {
    Full,
    Flushed,
    Unconfirmed,
}

#[cfg(unix)]
fn unsupported(e: &Error) -> bool {
    e.raw_os_error().is_some_and(|code| {
        [
            libc::ENOTSUP,
            libc::EOPNOTSUPP,
            libc::ENOSYS,
            libc::EINVAL,
            libc::ENOTTY,
        ]
        .contains(&code)
    })
}

#[cfg(unix)]
fn decide(
    full: std::io::Result<()>,
    plain: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<Durability> {
    match full {
        Ok(()) => Ok(Durability::Full),
        Err(e) if unsupported(&e) => match plain() {
            Ok(()) => Ok(Durability::Flushed),
            Err(e) if unsupported(&e) => Ok(Durability::Unconfirmed),
            Err(e) => Err(e),
        },
        Err(e) => Err(e),
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static CLOSE_ERROR: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn set_close_error(code: Option<i32>) {
    CLOSE_ERROR.set(code);
}

fn close_checked(file: File) -> std::io::Result<()> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(code) = CLOSE_ERROR.get() {
        return Err(std::io::Error::from_raw_os_error(code));
    }
    #[cfg(unix)]
    {
        use std::os::fd::IntoRawFd;
        // SAFETY: `into_raw_fd` hands over the only owner. Never retried: the descriptor
        // is gone even when close fails.
        if unsafe { libc::close(file.into_raw_fd()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    #[cfg(not(unix))]
    drop(file);
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static SYNC_ERRORS: std::cell::Cell<(Option<i32>, Option<i32>)> = const { std::cell::Cell::new((None, None)) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn set_sync_errors(full: Option<i32>, plain: Option<i32>) {
    SYNC_ERRORS.set((full, plain));
}

/// Some shares reject Apple's full flush but accept ordinary fsync.
pub fn sync_file(file: &File) -> std::io::Result<Durability> {
    #[cfg(any(test, feature = "test-support"))]
    let full = SYNC_ERRORS.get().0.map_or_else(
        || file.sync_all(),
        |code| Err(Error::from_raw_os_error(code)),
    );
    #[cfg(not(any(test, feature = "test-support")))]
    let full = file.sync_all();
    #[cfg(not(unix))]
    return full.map(|()| Durability::Full);
    #[cfg(unix)]
    decide(full, || {
        use std::os::fd::AsRawFd;
        #[cfg(any(test, feature = "test-support"))]
        if let Some(code) = SYNC_ERRORS.get().1 {
            return Err(Error::from_raw_os_error(code));
        }
        // SAFETY: the borrowed file keeps the descriptor open throughout the call.
        if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
            Ok(())
        } else {
            Err(Error::last_os_error())
        }
    })
}

/// Syncs and closes a finished file. SMB shares report "disk full" only at this close, which
/// `drop` discards, and `stat` on the open file still shows the full size. Call this before
/// reporting success or removing the source.
pub fn sync_at(file: File, path: &Path) -> std::io::Result<Durability> {
    let length = file.metadata()?.len();
    let durability = sync_file(&file)?;
    close_checked(file)?;
    if std::fs::File::open(path)?.metadata()?.len() != length {
        return Err(std::io::Error::other("file is incomplete after closing"));
    }
    match durability {
        Durability::Full => {}
        Durability::Flushed => log::debug!(target: "datei", "Flushed: {}", path.display()),
        Durability::Unconfirmed => log::warn!(target: "datei", "Unconfirmed: {}", path.display()),
    }
    Ok(durability)
}

#[cfg(all(test, unix))]
#[test]
fn sync_only_downgrades_unsupported_operations() {
    let err = |code| Err(Error::from_raw_os_error(code));
    assert_eq!(decide(Ok(()), || unreachable!()).unwrap(), Durability::Full);
    for code in [
        libc::ENOTSUP,
        libc::EOPNOTSUPP,
        libc::ENOSYS,
        libc::EINVAL,
        libc::ENOTTY,
    ] {
        assert_eq!(decide(err(code), || Ok(())).unwrap(), Durability::Flushed);
        assert_eq!(
            decide(err(code), || err(code)).unwrap(),
            Durability::Unconfirmed
        );
    }
    for code in [libc::EIO, libc::ENOSPC, libc::EDQUOT] {
        assert_eq!(
            decide(err(code), || unreachable!())
                .unwrap_err()
                .raw_os_error(),
            Some(code)
        );
        assert_eq!(
            decide(err(libc::ENOTSUP), || err(code))
                .unwrap_err()
                .raw_os_error(),
            Some(code)
        );
    }
}

/// A verbatim UNC share without a final separator can leave the physical
/// root separator in the remainder. Keep all other components for validation.
pub fn strip_root(
    path: &Path,
    root: impl AsRef<Path>,
) -> Result<&Path, std::path::StripPrefixError> {
    let root = root.as_ref();
    let relative = path.strip_prefix(root)?;
    #[cfg(windows)]
    if root.has_root() {
        let mut parts = relative.components();
        if parts.next() == Some(std::path::Component::RootDir) {
            return Ok(parts.as_path());
        }
    }
    Ok(relative)
}

/// Largest model file (STL/OBJ) that is read into memory. Real models stay far
/// below; parsing needs roughly another 1.5x of the file size.
pub const MAX_MODEL_FILE_BYTES: u64 = 1024 * 1024 * 1024;

/// Opens `path` for reading if it is a regular file. On Unix the file is
/// opened non-blocking, so a FIFO fails the type check instead of hanging;
/// the check runs on the opened handle, so the path can't be swapped between
/// check and use.
pub fn open_regular(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "keine reguläre Datei"));
    }
    Ok(file)
}

/// Reads a regular file completely, but at most `max` bytes; a larger file is
/// an error instead of a huge allocation.
pub fn read_bounded(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    let file = open_regular(path)?;
    if file.metadata()?.len() > max {
        return Err(Error::new(ErrorKind::InvalidData, "Datei ist zu groß"));
    }
    let mut bytes = Vec::new();
    // The size can still grow after the check; `take` keeps the read finite.
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(Error::new(ErrorKind::InvalidData, "Datei ist zu groß"));
    }
    Ok(bytes)
}

/// Creates `path` exclusively (never follows a symlink, never replaces a file)
/// and, on Unix, readable only by the owner from the first moment on - a
/// chmod afterwards leaves a window in which others can open the file.
pub fn create_new_private(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Creates a new private file `<prefix>.<pid>-<nanos>-<n><suffix>` in `dir`.
/// A fixed name would collide with a leftover or a second run in the same
/// process (`create_new` then fails with "File exists"); a name taken by
/// someone else (e.g. a planted symlink) is skipped, never opened.
pub fn create_private_temp(
    dir: &Path,
    prefix: &str,
    suffix: &str,
) -> std::io::Result<(std::path::PathBuf, File)> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let mut last_err = None;
    for attempt in 0..16 {
        let candidate = dir.join(format!(
            "{prefix}.{}-{nanos}-{attempt}{suffix}",
            std::process::id()
        ));
        match create_new_private(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("no temp file could be created")))
}

// Data directory for the own user only (relevant on multi-user systems).
#[cfg(unix)]
pub fn harden_permissions(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if path.is_dir() { 0o700 } else { 0o600 };
    if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)) {
        log::error!(target: "permissions", "could not harden file permissions for {path:?}: {e}");
    }
}

#[cfg(not(unix))]
pub fn harden_permissions(_path: &std::path::Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unique_test_dir;

    #[test]
    fn ordinary_roots_match_strip_prefix() {
        for (path, root) in [
            ("models/sub/a.stl", "models"),
            ("models/../outside", "models"),
            ("models", "models"),
            ("models2/file", "models"),
            ("/models/file", ""),
            ("/models/file", "/"),
        ] {
            let path = Path::new(path);
            assert_eq!(strip_root(path, root).ok(), path.strip_prefix(root).ok());
        }
    }

    #[cfg(windows)]
    #[test]
    fn unc_share_remainder_is_relative() {
        for root in [r"\\?\UNC\server\share", r"\\server\share"] {
            let path = std::path::PathBuf::from(format!(r"{root}\sub\a.stl"));
            for base in [root.to_owned(), format!(r"{root}\")] {
                assert_eq!(strip_root(&path, base).unwrap(), Path::new(r"sub\a.stl"));
            }
            assert!(strip_root(&path, format!("{root}2")).is_err());
        }
    }

    #[test]
    fn reads_a_regular_file() {
        let path = unique_test_dir("safe_file_regular").join("a.stl");
        std::fs::write(&path, b"solid").unwrap();
        assert_eq!(read_bounded(&path, 100).unwrap(), b"solid");
    }

    #[test]
    fn rejects_a_file_over_the_limit() {
        let path = unique_test_dir("safe_file_big").join("a.stl");
        std::fs::write(&path, vec![0u8; 101]).unwrap();
        assert_eq!(
            read_bounded(&path, 100).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }

    #[test]
    fn rejects_a_directory() {
        let dir = unique_test_dir("safe_file_dir");
        assert!(open_regular(&dir).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_a_device_without_reading_it() {
        let err = read_bounded(Path::new("/dev/zero"), 100).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_a_fifo_without_blocking() {
        let path = unique_test_dir("safe_file_fifo").join("pipe.stl");
        let c_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        assert_eq!(
            open_regular(&path).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }

    /// Every parser entry that takes a path must reject special files at once.
    #[cfg(unix)]
    #[test]
    fn model_parsers_reject_devices_and_fifos_without_hanging() {
        let fifo = unique_test_dir("parser_fifo").join("pipe.stl");
        let c_path = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for path in [Path::new("/dev/zero"), fifo.as_path()] {
                let results = [
                    crate::stl::parse_stl_file(path).is_err(),
                    crate::obj::parse_obj_file(path).is_err(),
                    crate::threemf::parse_3mf_file(path).is_err(),
                    crate::threemf::extract_render_meshes_from_path(path).is_err(),
                ];
                let _ = tx.send(results);
            }
        });
        for _ in 0..2 {
            let results = rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("parsers must not hang on /dev/zero or a FIFO");
            assert_eq!(results, [true; 4]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_private_file_is_0600_from_the_start_and_never_replaces_anything() {
        use std::os::unix::fs::PermissionsExt;
        let dir = unique_test_dir("private_new");
        let path = dir.join("a.db");
        let file = create_new_private(&path).unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(
            create_new_private(&path).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );

        let target = dir.join("victim.txt");
        std::fs::write(&target, b"KEEP").unwrap();
        let link = dir.join("link.db");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(create_new_private(&link).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"KEEP");
    }
}

#[cfg(test)]
mod close_error_tests {
    use crate::unique_test_dir;

    /// A full SMB share reports "disk full" only at close: nothing may look finished then.
    #[test]
    fn a_failing_close_keeps_the_source_and_the_old_backup() {
        let dir = unique_test_dir("close_error");
        std::fs::create_dir_all(&dir).unwrap();
        let (source, target, archive) = (dir.join("a.stl"), dir.join("b.stl"), dir.join("k.zip"));
        std::fs::write(&source, b"mesh").unwrap();
        std::fs::write(&archive, b"old backup").unwrap();

        super::set_close_error(Some(28));
        let moved = crate::import::placement::move_file_by_copy(&source, &target);
        let backup = crate::catalog_export::write_zip_atomically(&source, "{}", &archive);
        super::set_close_error(None);

        assert!(moved.is_err() && backup.is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"mesh");
        assert!(!target.exists());
        assert_eq!(std::fs::read(&archive).unwrap(), b"old backup");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no temp file left");
    }
}
