fn main() {
    ensure_engine_placeholder();
    tauri_build::build()
}

/// The model splitter engine ships as a sidecar (`bundle.externalBin`), and the bundler
/// insists on the file `binaries/mf-splitter-engine-<target triple>[.exe]`. Release builds
/// put the real program there first (`tools/stage-splitter-engine.sh`); every other build
/// (tests, `tauri dev`) gets an empty placeholder, which the app treats as "engine missing".
fn ensure_engine_placeholder() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let exe = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let dir = std::path::Path::new("binaries");
    let path = dir.join(format!("mf-splitter-engine-{target}{exe}"));
    if !path.exists() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&path, b"");
    }
    println!("cargo:rerun-if-changed=binaries");
}
