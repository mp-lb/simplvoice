//! Delivers text to the clipboard with pbcopy.

use std::io::Write;
use std::process::{Command, Stdio};

pub fn copy(text: &str) -> anyhow::Result<()> {
    let mut child = Command::new("pbcopy").stdin(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(text.as_bytes())?;
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "pbcopy exited with {status}");
    Ok(())
}
