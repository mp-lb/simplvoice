//! simplvoice on a desktop it doesn't run on yet: a window that says so,
//! with a link to follow along. Nothing else is built for it.

use std::process::ExitCode;
use tauri::{WebviewUrl, WebviewWindowBuilder};

/// The desktop's name, as the window shows it.
const DESKTOP: &str = if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(target_os = "windows") {
    "Windows"
} else {
    "this computer"
};

pub fn run() -> ExitCode {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            // The window reads this before it draws, and shows only the notice.
            let script = format!("window.__SIMPLVOICE_UNSUPPORTED__ = {DESKTOP:?};");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("simplvoice")
                .inner_size(480.0, 360.0)
                .initialization_script(&script)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!());
    match app {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("simplvoice: {e}");
            ExitCode::FAILURE
        }
    }
}
