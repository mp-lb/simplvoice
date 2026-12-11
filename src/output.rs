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

/// Tidies model output: trims it and drops Whisper's markers for silence
/// such as "[BLANK_AUDIO]" or "(silence)".
pub fn clean(text: &str) -> String {
    let text = text.trim();
    let is_marker = |s: &str| {
        (s.starts_with('[') && s.ends_with(']')) || (s.starts_with('(') && s.ends_with(')'))
    };
    if is_marker(text) {
        String::new()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn drops_silence_markers() {
        assert_eq!(clean(" [BLANK_AUDIO] "), "");
        assert_eq!(clean("(silence)"), "");
        assert_eq!(clean("  Hello there. "), "Hello there.");
    }
}
