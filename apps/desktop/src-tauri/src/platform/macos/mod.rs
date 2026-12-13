//! macOS on Apple Silicon.

pub mod autostart;
pub mod bubble;
pub mod clipboard;
pub mod runtime;
pub mod secrets;
pub mod shortcut;

pub use runtime::Runtime;

use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();

/// The running app, for the shortcut and the bubble. Set by `start`.
fn app() -> Option<&'static AppHandle> {
    APP.get()
}

/// Gets the process ready for the window. Nothing to do on macOS.
pub fn prepare() {}

/// Sets up the desktop once the app runs: no Dock icon until the window
/// opens, the global shortcut, and the bubble.
pub fn start(app: &AppHandle) -> anyhow::Result<()> {
    let _ = APP.set(app.clone());
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    shortcut::start(app)
}

/// Shows simplvoice in the Dock and the menu bar while its window is open,
/// and hides it again once it closes.
pub fn window_open(app: &AppHandle, open: bool) {
    let _ = app.set_activation_policy(if open {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    });
}

/// Where simplvoice keeps files for other programs while it runs: a folder
/// in the user's own temporary folder.
pub fn runtime_dir() -> PathBuf {
    std::env::temp_dir().join("simplvoice")
}

/// The program to run simplvoice again, for start at login.
pub fn program() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

/// Where the desktop's own settings (the shortcut, the bubble) live.
fn settings_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("simplvoice")
}

/// macOS keeps the 12- or 24-hour choice in the locale, which the window
/// already follows.
pub fn twelve_hour_clock() -> Option<bool> {
    None
}
