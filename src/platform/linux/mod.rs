//! GNOME on Wayland.

pub mod autostart;
pub mod bubble;
pub mod clipboard;
pub mod runtime;
pub mod secrets;
pub mod shortcut;

pub use runtime::Runtime;

use gio::prelude::*;

/// Where simplvoice keeps files for other programs while it runs:
/// $XDG_RUNTIME_DIR/simplvoice.
pub fn runtime_dir() -> std::path::PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("simplvoice")
}

/// A GNOME settings schema, if this desktop has it.
fn settings(schema: &str) -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(schema, true)?;
    Some(gio::Settings::new(schema))
}

/// Whether the desktop shows times on a 12-hour clock.
pub fn twelve_hour_clock() -> bool {
    settings("org.gnome.desktop.interface").is_some_and(|s| s.string("clock-format") == "12h")
}
