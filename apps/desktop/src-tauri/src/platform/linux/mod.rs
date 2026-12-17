//! GNOME on Wayland.

pub mod autostart;
pub mod bubble;
pub mod clipboard;
pub mod rpm;
pub mod runtime;
pub mod secrets;
pub mod shortcut;

pub use runtime::Runtime;

use gio::prelude::*;

/// Gets the process ready for the window, before any threads start. With
/// NVIDIA's driver on Wayland, the window's GL drawing can wait forever for
/// the compositor to release a buffer, freezing the main thread. These turn
/// off the paths that hang: explicit sync in NVIDIA's EGL, and WebKit's
/// DMA-BUF renderer. A value the user set themselves wins.
pub fn prepare() {
    for (name, value) in [
        ("__NV_DISABLE_EXPLICIT_SYNC", "1"),
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
    ] {
        if std::env::var_os(name).is_none() {
            // SAFETY: called first thing in main, while there's one thread.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

/// Where simplvoice keeps files for other programs while it runs:
/// $XDG_RUNTIME_DIR/simplvoice.
pub fn runtime_dir() -> std::path::PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("simplvoice")
}

/// The program to run simplvoice again, for the shortcut and start at login.
/// An AppImage runs from a temporary mount that changes every launch, so it's
/// the AppImage file itself.
pub fn program() -> std::io::Result<std::path::PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(appimage) => Ok(appimage.into()),
        None => std::env::current_exe(),
    }
}

/// A GNOME settings schema, if this desktop has it.
fn settings(schema: &str) -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(schema, true)?;
    Some(gio::Settings::new(schema))
}

/// Whether the desktop shows times on a 12-hour clock, if it says.
pub fn twelve_hour_clock() -> Option<bool> {
    Some(settings("org.gnome.desktop.interface").is_some_and(|s| s.string("clock-format") == "12h"))
}

/// Sets up the desktop once the app runs: brings an installed bubble up to
/// date with this build.
pub fn start(_app: &tauri::AppHandle) -> anyhow::Result<()> {
    bubble::update();
    Ok(())
}

/// The window opened or closed. Nothing changes on GNOME.
pub fn window_open(_app: &tauri::AppHandle, _open: bool) {}
