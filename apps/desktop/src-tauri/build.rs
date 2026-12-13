fn main() {
    // `supported`: a desktop simplvoice runs on. Elsewhere the app only says
    // it doesn't work there yet (see src/unsupported.rs).
    println!("cargo::rustc-check-cfg=cfg(supported)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if os == "linux" || (os == "macos" && arch == "aarch64") {
        println!("cargo::rustc-cfg=supported");
    }
    tauri_build::build()
}
