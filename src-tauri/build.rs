fn main() {
    ensure_sidecar_placeholders();
    tauri_build::build()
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
    for name in ["mf-splitter-engine", "mf-splitter-mcp"] {
        let path = dir.join(format!("{name}-{target}{exe}"));
        if !path.exists() {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&path, b"");
        }
    }
    println!("cargo:rerun-if-changed=binaries");
}
