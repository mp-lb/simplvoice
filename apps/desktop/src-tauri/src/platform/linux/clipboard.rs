//! Delivers text to the clipboard with wl-copy. GNOME only lets the focused
//! window set the clipboard, and wl-copy has a workaround for that.

use std::io::Write;
use std::process::{Command, Stdio};

pub fn copy(text: &str) -> anyhow::Result<()> {
    let mut child = Command::new("wl-copy").stdin(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(text.as_bytes())?;
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "wl-copy exited with {status}");
    Ok(())
}
