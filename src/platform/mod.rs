//! What each desktop does its own way: the clipboard, API keys, the global
//! shortcut, the recording bubble and starting at login. Only Linux (GNOME
//! on Wayland) for now; another desktop gets a module with the same names.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
