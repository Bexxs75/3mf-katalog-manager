//! The MCP bridge program `mf-splitter-mcp` ships inside the app as a sidecar. An AppImage mounts
//! itself at a new `/tmp/.mount_…` path on every start, so a client configuration that names the
//! bundled file would break at the next launch. Switching AI access on therefore copies the
//! program to a fixed place in the app's own data folder (`<app data>/mcp/mf-splitter-mcp`) and
//! the settings show that path. The path is only ever shown to the user in the window, never sent
//! to the AI. Every platform uses the same copy, so there is one code path to trust.
//!
//! The copy gives no new access: it is the same program the app ships, owned by the user, in a
//! folder only the user can enter. The session key is not part of the file or its name.

use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

/// File name of the bundled and of the provided program on this platform.
pub(super) fn program_name() -> &'static str {
    if cfg!(windows) {
        "mf-splitter-mcp.exe"
    } else {
        "mf-splitter-mcp"
    }
}

/// The program as the bundler placed it next to the executable. An empty file is the placeholder
/// of a development build and counts as missing.
pub(super) fn bundled_path(exe_dir: &Path) -> Option<PathBuf> {
    let path = exe_dir.join(program_name());
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => Some(path),
        _ => None,
    }
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Makes `dir` a private folder (0700 on Unix) and refuses a symlink or a non-folder in its place.
fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Err(std::io::Error::other(
                "target folder is a link or not a folder",
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::create_dir_all(dir)?,
        Err(e) => return Err(e),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Not the owner: this fails and the whole provision fails with it.
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(unix)]
fn make_private_exec(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn make_private_exec(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Puts `source` at `<dir>/<program name>` and returns that path. A file that already holds the
/// same bytes stays untouched; a different one is replaced by writing a new file next to it and
/// renaming it over the old one, so a client never starts a half-written program. A link at the
/// target is replaced as a link: nothing it points to is read or written.
pub(super) fn provide(source: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let bytes = std::fs::read(source)?;
    if bytes.is_empty() {
        return Err(std::io::Error::other("bundled program is empty"));
    }
    ensure_private_dir(dir)?;
    let target = dir.join(program_name());

    if let Ok(meta) = std::fs::symlink_metadata(&target) {
        if meta.is_file() && meta.len() == bytes.len() as u64 {
            if let Ok(old) = std::fs::read(&target) {
                if digest(&old) == digest(&bytes) {
                    make_private_exec(&target)?;
                    return Ok(target);
                }
            }
        }
    }

    // create_new never follows a link at the temporary name either.
    let tmp = dir.join(format!(".{}.{}.tmp", program_name(), std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o700);
        }
        let mut file = options.open(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        make_private_exec(&tmp)?;
        std::fs::rename(&tmp, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mfk-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn source(root: &Path, bytes: &[u8]) -> PathBuf {
        let path = root.join("source-program");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_new_place_gets_the_program_and_the_folder_is_private() {
        let root = scratch("new");
        let dir = root.join("data").join("mcp");
        let out = provide(&source(&root, b"program v1"), &dir).unwrap();
        assert_eq!(out, dir.join(program_name()));
        assert_eq!(std::fs::read(&out).unwrap(), b"program v1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&out).unwrap().permissions().mode() & 0o777, 0o700);
        }
        // No leftover temporary file.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_identical_file_stays_untouched() {
        let root = scratch("same");
        let dir = root.join("mcp");
        let src = source(&root, b"same bytes");
        let out = provide(&src, &dir).unwrap();
        let before = std::fs::metadata(&out).unwrap().modified().unwrap();
        #[cfg(unix)]
        let inode = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(&out).unwrap().ino()
        };
        std::thread::sleep(std::time::Duration::from_millis(20));
        provide(&src, &dir).unwrap();
        assert_eq!(std::fs::metadata(&out).unwrap().modified().unwrap(), before);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(&out).unwrap().ino(), inode);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_different_file_is_replaced_by_a_new_one_not_rewritten_in_place() {
        let root = scratch("replace");
        let dir = root.join("mcp");
        let out = provide(&source(&root, b"old program"), &dir).unwrap();
        #[cfg(unix)]
        let old_inode = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(&out).unwrap().ino()
        };
        let out2 = provide(&source(&root, b"new, longer program"), &dir).unwrap();
        assert_eq!(out, out2);
        assert_eq!(std::fs::read(&out2).unwrap(), b"new, longer program");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_ne!(std::fs::metadata(&out2).unwrap().ino(), old_inode);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_target_is_replaced_not_followed() {
        let root = scratch("link");
        let dir = root.join("mcp");
        std::fs::create_dir_all(&dir).unwrap();
        let victim = root.join("victim");
        std::fs::write(&victim, b"precious").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join(program_name())).unwrap();
        let out = provide(&source(&root, b"program"), &dir).unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
        assert!(!std::fs::symlink_metadata(&out).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&out).unwrap(), b"program");
        // A link with the same bytes behind it is no regular file either: it is replaced too.
        let _ = std::fs::remove_file(&out);
        std::fs::write(&victim, b"program").unwrap();
        std::os::unix::fs::symlink(&victim, &out).unwrap();
        let again = provide(&source(&root, b"program"), &dir).unwrap();
        assert!(!std::fs::symlink_metadata(&again).unwrap().file_type().is_symlink());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_folder_is_refused() {
        let root = scratch("dirlink");
        let real = root.join("elsewhere");
        std::fs::create_dir_all(&real).unwrap();
        let dir = root.join("mcp");
        std::os::unix::fs::symlink(&real, &dir).unwrap();
        assert!(provide(&source(&root, b"program"), &dir).is_err());
        assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_temporary_symlink_is_not_followed() {
        let root = scratch("tmplink");
        let dir = root.join("mcp");
        std::fs::create_dir_all(&dir).unwrap();
        let victim = root.join("victim");
        std::fs::write(&victim, b"precious").unwrap();
        let tmp = dir.join(format!(".{}.{}.tmp", program_name(), std::process::id()));
        std::os::unix::fs::symlink(&victim, &tmp).unwrap();
        provide(&source(&root, b"program"), &dir).unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_empty_or_missing_source_is_refused_and_leaves_nothing() {
        let root = scratch("empty");
        let dir = root.join("mcp");
        assert!(provide(&source(&root, b""), &dir).is_err());
        assert!(provide(&root.join("nope"), &dir).is_err());
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_bundled_placeholder_counts_as_missing() {
        let root = scratch("bundled");
        assert!(bundled_path(&root).is_none());
        std::fs::write(root.join(program_name()), b"").unwrap();
        assert!(bundled_path(&root).is_none());
        std::fs::write(root.join(program_name()), b"x").unwrap();
        assert!(bundled_path(&root).is_some());
        let _ = std::fs::remove_dir_all(&root);
    }
}
