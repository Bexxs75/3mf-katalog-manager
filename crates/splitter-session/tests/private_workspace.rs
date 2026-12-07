//! SEC-001 under the usual umask (022): job folders, their owner file and input copies are
//! private from the start, while a plain `create_dir_all` next to them is open to others. The
//! umask is process-wide, so this binary holds only this test.
#![cfg(unix)]

use splitter_session::workspace::{ensure_private_dir, sweep_orphan_jobs, OWNER_FILE};
use splitter_session::{CopyLimits, InputSnapshot, JobDir};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

#[test]
fn everything_the_splitter_makes_is_private_under_umask_022() {
    // SAFETY: umask has no preconditions; this test binary runs no other test at the same time.
    unsafe { libc::umask(0o022) };
    let base = std::env::temp_dir().join(format!(
        "splitter-session-umask-{}",
        splitter_session::random_token().unwrap()
    ));
    std::fs::create_dir_all(&base).unwrap();
    // What the old code made: open to everybody.
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("copy.3mf"), b"x").unwrap();
    assert_eq!(mode(&plain), 0o755, "the umask is really 022");
    assert_eq!(mode(&plain.join("copy.3mf")), 0o644);

    let root = base.join("cache").join("splitter");
    ensure_private_dir(&root).unwrap();
    let jobs = root.join("jobs");
    let job = JobDir::create(&jobs).unwrap();
    let model = base.join("model.3mf");
    std::fs::write(&model, b"the user's model").unwrap();
    std::fs::set_permissions(&model, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (_, copies) = InputSnapshot::copy_into(
        std::slice::from_ref(&model),
        job.path(),
        &CopyLimits::default(),
    )
    .unwrap();
    assert_eq!(mode(&root), 0o700);
    assert_eq!(mode(&jobs), 0o700);
    assert_eq!(mode(job.path()), 0o700);
    assert_eq!(mode(&job.path().join(OWNER_FILE)), 0o600);
    assert_eq!(mode(&copies[0]), 0o600);

    // A root someone opened is closed again before it is used.
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
    ensure_private_dir(&root).unwrap();
    assert_eq!(mode(&root), 0o700);

    // The running job is no orphan; once it ended, nothing is left to sweep.
    assert_eq!(sweep_orphan_jobs(&jobs), 0);
    assert!(job.path().is_dir());
    drop(job);
    assert_eq!(std::fs::read_dir(&jobs).unwrap().count(), 0);
    std::fs::remove_dir_all(&base).unwrap();
}
