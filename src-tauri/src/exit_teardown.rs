//! Ends the process on Linux before the shared libraries run their destructors.
//!
//! The window toolkit (tao) reads X11 key events on a thread that never stops. While `exit()` unloads
//! the libraries, libX11 frees its global lock; a key event arriving after that (often the release of
//! Alt+F4) makes the thread lock a null pointer, and an orderly quit ends as a crash. The hook runs
//! after every exit handler registered later and before the library destructors, so it only skips work
//! the kernel does anyway. It covers every way out, including the restart after an update.

use std::ffi::{c_int, c_void};

extern "C" {
    // glibc only: unlike `atexit` the handler receives the exit code.
    fn on_exit(handler: extern "C" fn(c_int, *mut c_void), arg: *mut c_void) -> c_int;
    fn fflush(stream: *mut c_void) -> c_int;
    fn _exit(code: c_int) -> !;
}

extern "C" fn leave(code: c_int, _arg: *mut c_void) {
    // SAFETY: a null stream flushes all C streams, as `exit()` would have done; `_exit` has no preconditions.
    unsafe {
        fflush(std::ptr::null_mut());
        _exit(code)
    }
}

/// Call once, early: handlers run in reverse order, so those registered later still run.
pub fn skip_library_teardown() {
    // SAFETY: `leave` is a plain function that ignores its argument.
    if unsafe { on_exit(leave, std::ptr::null_mut()) } != 0 {
        eprintln!("could not register the exit hook");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHILD: &str = "EXIT_TEARDOWN_TEST_CHILD";
    const MARKER: &str = "library teardown ran";

    // Stands in for a library destructor: the loader runs it at the end of `exit()`.
    #[used]
    #[link_section = ".fini_array"]
    static TEARDOWN: extern "C" fn() = {
        extern "C" fn teardown() {
            if std::env::var_os(CHILD).is_some() {
                eprintln!("{MARKER}");
            }
        }
        teardown
    };

    #[test]
    fn child() {
        match std::env::var(CHILD).as_deref() {
            Ok("hook") => skip_library_teardown(),
            Ok(_) => {}
            Err(_) => return,
        }
        std::process::exit(7);
    }

    fn run_child(mode: &str) -> (Option<i32>, bool) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "exit_teardown::tests::child", "--nocapture"])
            .env(CHILD, mode)
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).contains(MARKER),
        )
    }

    #[test]
    fn the_hook_skips_the_teardown_and_keeps_the_exit_code() {
        assert_eq!(run_child("plain"), (Some(7), true));
        assert_eq!(run_child("hook"), (Some(7), false));
    }
}
