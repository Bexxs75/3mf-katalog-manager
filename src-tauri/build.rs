fn main() {
    // The macOS bundling step rewrites the OCCT install names in the
    // finished binary; install_name_tool can only lengthen them when the
    // linker left room in the Mach-O header. Applies to the app binary only,
    // so the dependency build cache stays valid.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-headerpad_max_install_names");
    }
    tauri_build::build()
}
