//! What each desktop does its own way: the clipboard, API keys, the global
//! shortcut, the recording bubble and starting at login. Linux (GNOME on
//! Wayland) and macOS on Apple Silicon; each has a module with the same names.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
