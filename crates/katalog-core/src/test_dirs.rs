//! Shared by the core, server and desktop test harnesses.
use std::{cell::RefCell, path::PathBuf};

// Fixtures often return a child path or pass a clone to another helper. Keep
// ownership on the libtest thread until it exits, including during unwinding.
thread_local! {
    static DIRS: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn unique_test_dir(name: &str) -> PathBuf {
    let dir = tempfile::Builder::new().prefix(name).tempdir().unwrap();
    let path = dir.path().to_owned();
    DIRS.with(|dirs| dirs.borrow_mut().push(dir));
    path
}

#[test]
fn removes_test_trees_on_return_and_panic() {
    for panic in [false, true] {
        let (send, receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let dir = unique_test_dir("cleanup");
            std::fs::create_dir(dir.join("nested")).unwrap();
            std::fs::write(dir.join("nested/file"), b"content").unwrap();
            send.send(dir).unwrap();
            assert!(!panic, "simulate a failed test");
        });
        assert_eq!(worker.join().is_err(), panic);
        assert!(!receive.recv().unwrap().exists());
    }
}
