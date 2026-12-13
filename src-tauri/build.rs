fn main() {
    ensure_sidecar_placeholders();
    // The macOS bundling step rewrites the OCCT install names in the
    // finished binary; install_name_tool can only lengthen them when the
    // linker left room in the Mach-O header. Applies to the app binary only,
    // so the dependency build cache stays valid.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-headerpad_max_install_names");
    }
    let real = real_sidecars_in_target_dir();
    tauri_build::build();
    restore_real_sidecars(real);
}

/// `tauri_build::build()` copies every `binaries/<name>-<triple>` over `<target dir>/<name>`
/// (remove, then copy). When that source is only the empty placeholder, a build script that runs
/// again would empty the real program that cargo built there, and tests starting it would fail
/// with "permission denied" (issue #172). So remember the real ones first, restore them after.
fn sidecar_names() -> [&'static str; 2] {
    ["mf-splitter-engine", "mf-splitter-mcp"]
}

/// `<target dir>` as tauri-build finds it: the parent of the `build` directory above `OUT_DIR`.
fn target_dir() -> Option<std::path::PathBuf> {
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR")?);
    let build = out_dir
        .ancestors()
        .find(|p| p.file_name() == Some("build".as_ref()))?;
    Some(build.parent()?.to_path_buf())
}

fn sidecar_file_name(name: &str) -> String {
    let windows = std::env::var("TARGET")
        .unwrap_or_default()
        .contains("windows");
    format!("{name}{}", if windows { ".exe" } else { "" })
}

fn real_sidecars_in_target_dir() -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let Some(dir) = target_dir() else {
        return Vec::new();
    };
    sidecar_names()
        .iter()
        .filter_map(|name| {
            let path = dir.join(sidecar_file_name(name));
            let bytes = std::fs::read(&path).ok().filter(|b| !b.is_empty())?;
            Some((path, bytes))
        })
        .collect()
}

fn restore_real_sidecars(real: Vec<(std::path::PathBuf, Vec<u8>)>) {
    for (path, bytes) in real {
        // Only undo the damage: a copy of a staged real program (release build) stays as it is.
        if std::fs::metadata(&path).map_or(true, |m| m.len() == 0) {
            let _ = std::fs::remove_file(&path);
            if std::fs::write(&path, &bytes).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
    }
}

/// The model splitter engine and the MCP bridge program (`mf-splitter-mcp`) ship as sidecars
/// (`bundle.externalBin`), and the bundler insists on the files
/// `binaries/<name>-<target triple>[.exe]`. Release builds put the real programs there first
/// (`tools/stage-splitter-engine.sh`); every other build (tests, `tauri dev`) gets empty
/// placeholders, which the app treats as "missing".
fn ensure_sidecar_placeholders() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let exe = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let dir = std::path::Path::new("binaries");
    for name in sidecar_names() {
        let path = dir.join(format!("{name}-{target}{exe}"));
        if !path.exists() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&path, b"");
        }
    }
    println!("cargo:rerun-if-changed=binaries");
}
