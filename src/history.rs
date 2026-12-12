//! Past dictations, kept on this computer in
//! ~/.local/share/simplvoice/history.jsonl, one JSON object per line, oldest
//! first. Turned on and off in the settings.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// When it was dictated, in milliseconds since the Unix epoch. Also the
    /// entry's id.
    pub at_ms: i64,
    pub text: String,
}

impl Entry {
    pub fn new(text: String) -> Self {
        let at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Self { at_ms, text }
    }
}

fn path() -> PathBuf {
    gtk::glib::user_data_dir()
        .join("simplvoice")
        .join("history.jsonl")
}

/// All entries, oldest first. Unreadable lines are skipped.
pub fn load() -> Vec<Entry> {
    std::fs::read_to_string(path())
        .map(|text| parse(&text))
        .unwrap_or_default()
}

fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| match serde_json::from_str(line) {
            Ok(entry) => Some(entry),
            Err(e) => {
                log::warn!("skipping unreadable history line: {e}");
                None
            }
        })
        .collect()
}

pub fn append(entry: &Entry) -> anyhow::Result<()> {
    let path = path();
    std::fs::create_dir_all(path.parent().unwrap())?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{}", serde_json::to_string(entry)?)?;
    Ok(())
}

/// Replaces the whole file, for deletes.
pub fn save(entries: &[Entry]) -> anyhow::Result<()> {
    let path = path();
    if entries.is_empty() {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => return Ok(()),
        }
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    let mut text = String::new();
    for entry in entries {
        text.push_str(&serde_json::to_string(entry)?);
        text.push('\n');
    }
    let tmp = path.with_extension("jsonl.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_and_skips_bad_ones() {
        let text =
            "{\"at_ms\":1,\"text\":\"Hello.\"}\nnot json\n\n{\"at_ms\":2,\"text\":\"Bye.\"}\n";
        let entries = parse(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].text, "Bye.");
    }
}
