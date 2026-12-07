//! The splitter's working folders on disk, private to the user (SEC-001).
//!
//! Model copies, job folders and results live below the app's cache folder. With a usual umask
//! (022) a plain `create_dir_all` makes them 0755 and a copy 0644, so another local user could
//! read a model the user keeps 0600. Everything here is made private from the start instead:
//!
//! * Folders are made with mode 0700 ([`create_private_dir`], [`create_private_dir_all`]); an
//!   existing folder ([`ensure_private_dir`]) must be a real folder (not a link) and is closed to
//!   0700 when it is open to others. Closing it needs the owner's right, so a folder of another
//!   user is refused (a writable foreign folder has group or other bits set, and `chmod` on it
//!   fails); a foreign 0700 folder cannot be written into at all.
//! * Files are made new with mode 0600 ([`create_private_file`]), never through a link.
//! * A job folder carries an owner file that its [`crate::JobDir`] keeps locked while the job
//!   runs. [`sweep_orphan_jobs`] removes job folders nobody holds any more (left behind by a crash
//!   or a kill) and spares every folder whose lock is held, also by another instance of the app.
//!
//! Windows: folders and files inherit the ACL of the app's cache folder below the user's profile
//! (`%LOCALAPPDATA%`), which lets in the user, SYSTEM and administrators only, the same protection
//! the bridge's token file relies on. No own DACL is set; links (reparse points) are refused as on
//! Unix. NOT RUN ON WINDOWS: this part is type-checked only.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Name of the owner file in a job folder.
pub const OWNER_FILE: &str = ".owner";

/// A job folder without an owner file is only taken for an orphan when it is at least this old:
/// a folder of another instance may be between its creation and its owner file right now.
pub const ORPHAN_GRACE: Duration = Duration::from_secs(60);

fn denied(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, what.to_string())
}

#[cfg(unix)]
fn dir_builder() -> fs::DirBuilder {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder
}

#[cfg(not(unix))]
fn dir_builder() -> fs::DirBuilder {
    fs::DirBuilder::new()
}

/// Makes the new folder `path` (mode 0700); fails when anything is there already.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    dir_builder().create(path)
}

/// Makes `path` and every missing folder above it with mode 0700 (a folder that exists stays as
/// it is). For folders below a private root ([`ensure_private_dir`]).
pub fn create_private_dir_all(path: &Path) -> io::Result<()> {
    let mut builder = dir_builder();
    builder.recursive(true);
    builder.create(path)
}

/// Makes the folder `dir` private, or checks and tightens an existing one: a real folder (no
/// link), mode 0700. Only the last part of `dir` is made or checked; the folders above it (the
/// app's cache folder) are made with the usual rights when missing.
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            match create_private_dir(dir) {
                Ok(()) => {}
                // Made by someone else meanwhile: checked below like any existing folder.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(denied("splitter folder is not a plain folder"));
    }
    tighten(dir, &meta)
}

#[cfg(unix)]
fn tighten(dir: &Path, meta: &fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if meta.permissions().mode() & 0o077 != 0 {
        // Fails for a folder of another user: only the owner may change the mode.
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|_| denied("splitter folder is open to others and not ours"))?;
        let again = fs::symlink_metadata(dir)?;
        if again.file_type().is_symlink() || again.permissions().mode() & 0o077 != 0 {
            return Err(denied("splitter folder is open to others"));
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn tighten(_dir: &Path, _meta: &fs::Metadata) -> io::Result<()> {
    // The profile's inherited ACL protects it (see the module comment).
    Ok(())
}

/// Opens the new file `path` for writing, mode 0600; never through a link, never an existing file.
pub fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Writes the owner file of the new job folder `dir` and locks it; the lock lasts as long as the
/// returned file is open. [`sweep_orphan_jobs`] leaves the folder alone while it is held.
pub(crate) fn claim_job_dir(dir: &Path) -> io::Result<File> {
    let mut file = create_private_file(&dir.join(OWNER_FILE))?;
    file.try_lock().map_err(|e| match e {
        fs::TryLockError::Error(e) => e,
        fs::TryLockError::WouldBlock => io::Error::other("job folder already claimed"),
    })?;
    // For a person looking at the folder; the lock is what counts.
    let _ = writeln!(file, "{}", std::process::id());
    Ok(file)
}

/// The names job folders get: 32 lowercase hex digits ([`crate::random_token`]).
fn is_job_name(name: &str) -> bool {
    name.len() == 32
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether the job folder `dir` is still held by a running job (of any instance of the app).
fn is_held(dir: &Path, meta: &fs::Metadata, now: SystemTime) -> bool {
    let owner = dir.join(OWNER_FILE);
    match fs::symlink_metadata(&owner) {
        Ok(m) if m.file_type().is_file() => match File::open(&owner) {
            Ok(file) => matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock)),
            // Cannot be opened: not ours to judge, leave it.
            Err(_) => true,
        },
        // No owner file (yet): young folders may be just being made.
        Err(e) if e.kind() == io::ErrorKind::NotFound => meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_none_or(|age| age < ORPHAN_GRACE),
        // Anything else at the owner's name: leave the folder alone.
        _ => true,
    }
}

/// Removes the job folders below `jobs_root` that no running job holds any more (the app or the
/// computer stopped while a job ran) and returns how many. Only folders named like job folders
/// are touched; a folder whose owner file is locked, or that is younger than [`ORPHAN_GRACE`]
/// without one, stays. Links are removed as links, never followed.
pub fn sweep_orphan_jobs(jobs_root: &Path) -> usize {
    sweep_orphan_jobs_at(jobs_root, SystemTime::now())
}

fn sweep_orphan_jobs_at(jobs_root: &Path, now: SystemTime) -> usize {
    let Ok(entries) = fs::read_dir(jobs_root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_str().is_some_and(is_job_name) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let gone = if meta.file_type().is_dir() {
            !is_held(&path, &meta, now) && fs::remove_dir_all(&path).is_ok()
        } else {
            // A link or file where a job folder belongs: not followed, just removed.
            fs::remove_file(&path).is_ok()
        };
        if gone {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "splitter-session-ws-{name}-{}",
                crate::random_token().unwrap()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn job_names_are_tokens_only() {
        assert!(is_job_name(&crate::random_token().unwrap()));
        assert!(!is_job_name("README"));
        assert!(!is_job_name(&"A".repeat(32)));
        assert!(!is_job_name(&"0".repeat(31)));
    }

    #[test]
    fn the_sweep_removes_unheld_folders_and_spares_held_young_and_foreign_ones() {
        let root = Dir::new("sweep");
        let held = crate::JobDir::create(&root.0).unwrap();
        // Left behind by a crash: owner file there, nobody holds it.
        let crashed = root.0.join(crate::random_token().unwrap());
        create_private_dir(&crashed).unwrap();
        drop(claim_job_dir(&crashed).unwrap());
        fs::write(crashed.join("input-0.3mf"), b"model").unwrap();
        // Without an owner file: young (spared) until the grace time is over.
        let bare = root.0.join(crate::random_token().unwrap());
        create_private_dir(&bare).unwrap();
        // Not a job folder of ours.
        let other = root.0.join("keep-me");
        create_private_dir(&other).unwrap();

        assert_eq!(sweep_orphan_jobs(&root.0), 1);
        assert!(!crashed.exists());
        assert!(held.path().is_dir() && bare.is_dir() && other.is_dir());

        let later = SystemTime::now() + ORPHAN_GRACE + Duration::from_secs(1);
        assert_eq!(sweep_orphan_jobs_at(&root.0, later), 1);
        assert!(!bare.exists());
        assert!(held.path().is_dir(), "a running job's folder stays");
        assert!(other.is_dir());
        let kept = held.path().to_path_buf();
        drop(held);
        assert!(!kept.exists());
        assert_eq!(sweep_orphan_jobs(&root.0), 0);
        assert_eq!(sweep_orphan_jobs(&root.0.join("missing")), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_jobs_folder_is_removed_without_following_it() {
        let root = Dir::new("sweep-link");
        let target = Dir::new("sweep-link-target");
        fs::write(target.0.join("precious"), b"x").unwrap();
        let link = root.0.join(crate::random_token().unwrap());
        std::os::unix::fs::symlink(&target.0, &link).unwrap();
        assert_eq!(sweep_orphan_jobs(&root.0), 1);
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(
            target.0.join("precious").is_file(),
            "the link target is untouched"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_private_folder_is_made_0700_and_an_open_one_closed_and_a_link_refused() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;
        let base = Dir::new("ensure");
        let made = base.0.join("cache").join("splitter");
        ensure_private_dir(&made).unwrap();
        assert_eq!(mode(&made), 0o700);
        fs::set_permissions(&made, fs::Permissions::from_mode(0o755)).unwrap();
        ensure_private_dir(&made).unwrap();
        assert_eq!(mode(&made), 0o700);
        let link = base.0.join("link");
        std::os::unix::fs::symlink(&made, &link).unwrap();
        assert_eq!(
            ensure_private_dir(&link).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        let file = base.0.join("file");
        fs::write(&file, b"").unwrap();
        assert!(ensure_private_dir(&file).is_err());
        create_private_dir_all(&made.join("a").join("b")).unwrap();
        assert_eq!(mode(&made.join("a")), 0o700);
        assert_eq!(mode(&made.join("a").join("b")), 0o700);
        let mut f = create_private_file(&made.join("x")).unwrap();
        f.write_all(b"x").unwrap();
        assert_eq!(mode(&made.join("x")), 0o600);
        assert!(
            create_private_file(&made.join("x")).is_err(),
            "never an existing file"
        );
    }
}
