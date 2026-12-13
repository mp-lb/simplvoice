fn main() {
    // `supported`: a desktop simplvoice runs on. Elsewhere the app only says
    // it doesn't work there yet (see src/unsupported.rs).
    println!("cargo::rustc-check-cfg=cfg(supported)");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo::rustc-cfg=supported");
    }
    tauri_build::build()
}
