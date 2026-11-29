//! Guard rails for test builds (pre-release AppImages and installers built for
//! trying out an unreleased branch).
//!
//! A test build is recognised by its Tauri identifier ending in `.test`, which
//! `tools/build-test-bundle.sh` sets through a `--config` override. That one
//! value already gives it its own data, config, cache and log folders and its
//! own single-instance name on every platform, because all of them derive from
//! the identifier. This module covers the two things the identifier alone does
//! not: a test build must never touch the user's start menu entry (see
//! `commands::linux_menu::context`) and must never replace itself with a
//! released version (see `commands::updater`). Both ask `active()`.
use std::sync::OnceLock;

/// Identifier suffix that marks a test build.
pub const TEST_SUFFIX: &str = ".test";

static ACTIVE: OnceLock<bool> = OnceLock::new();

pub fn is_test_identifier(identifier: &str) -> bool {
    identifier.ends_with(TEST_SUFFIX)
}

/// Remembers the kind of this build once, before any plugin or command runs.
pub fn init(identifier: &str) {
    let _ = ACTIVE.set(is_test_identifier(identifier));
}

pub fn active() -> bool {
    ACTIVE.get().copied().unwrap_or(false)
}

/// Window title: a test build says so in the title bar as well.
pub fn window_title(base: &str, identifier: &str) -> String {
    if is_test_identifier(identifier) {
        format!("{base} - TEST (own data)")
    } else {
        base.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGULAR: &str = "com.thebexxs.mfkatalogmanager";

    #[test]
    fn only_the_test_suffix_marks_a_test_build() {
        assert!(is_test_identifier("com.thebexxs.mfkatalogmanager.test"));
        assert!(!is_test_identifier(REGULAR));
        assert!(!is_test_identifier("com.thebexxs.mfkatalogmanager.preview"));
        assert!(!is_test_identifier("com.thebexxs.mfkatalogmanager.testing"));
    }

    #[test]
    fn test_identifier_gets_its_own_data_and_log_folders() {
        let test = format!("{REGULAR}{TEST_SUFFIX}");
        let base = std::path::Path::new("/data");
        assert_ne!(base.join(REGULAR), base.join(&test));
        assert_ne!(
            crate::log_target::log_dir(REGULAR),
            crate::log_target::log_dir(&test)
        );
    }

    #[test]
    fn window_title_is_marked_only_for_test_builds() {
        assert_eq!(window_title("App", REGULAR), "App");
        assert!(window_title("App", &format!("{REGULAR}.test")).contains("TEST"));
    }
}
