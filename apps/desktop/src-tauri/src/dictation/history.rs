//! Past dictations, kept on this computer: each one's recording in
//! ~/.local/share/simplvoice/recordings/<at_ms>.wav, and the list in
//! ~/.local/share/simplvoice/history.jsonl, one JSON object per line, oldest
//! first. An entry is written when recording stops and gets its text once
//! it's transcribed, so a dictation that fails or is interrupted keeps its
//! recording to transcribe again. Turned on and off in the settings.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// When it was dictated, in milliseconds since the Unix epoch. Also the
    /// entry's id and its recording's name.
    pub at_ms: i64,
    /// The transcript, once there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Why the last transcription failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Entry {
    /// A dictation that hasn't been transcribed yet.
    pub fn new() -> Self {
        let at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Self {
            at_ms,
            text: None,
            error: None,
        }
    }
}

fn dir() -> PathBuf {
    super::paths::data()
}

fn path() -> PathBuf {
    dir().join("history.jsonl")
}

fn recordings() -> PathBuf {
    dir().join("recordings")
}

/// Where an entry's recording is, if it was kept.
pub fn recording(at_ms: i64) -> Option<PathBuf> {
    Some(recordings().join(format!("{at_ms}.wav"))).filter(|p| p.exists())
}

pub fn save_recording(at_ms: i64, samples: &[f32]) -> anyhow::Result<()> {
    std::fs::create_dir_all(recordings())?;
    let audio = super::wav::encode(samples, super::recorder::TARGET_RATE);
    std::fs::write(recordings().join(format!("{at_ms}.wav")), audio)?;
    Ok(())
}

/// An entry's recording as 16 kHz samples, ready to transcribe again.
pub fn load_recording(at_ms: i64) -> anyhow::Result<Vec<f32>> {
    let path = recording(at_ms).ok_or_else(|| anyhow::anyhow!("its recording wasn't kept"))?;
    let (samples, rate) = super::wav::decode(&std::fs::read(path)?)?;
    anyhow::ensure!(
        rate == super::recorder::TARGET_RATE,
        "its recording is {rate} Hz"
    );
    Ok(samples)
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn delete_recording(at_ms: i64) -> anyhow::Result<()> {
    Ok(remove(&recordings().join(format!("{at_ms}.wav")))?)
}

/// The recordings that were kept, and the space they take.
pub struct Recorded {
    pub ids: std::collections::HashSet<i64>,
    /// In bytes.
    pub size: u64,
}

pub fn recorded() -> Recorded {
    let mut recorded = Recorded {
        ids: Default::default(),
        size: 0,
    };
    for file in std::fs::read_dir(recordings())
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = file.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".wav")) else {
            continue;
        };
        if let Ok(id) = id.parse() {
            recorded.ids.insert(id);
        }
        recorded.size += file.metadata().map(|m| m.len()).unwrap_or(0);
    }
    recorded
}

pub fn delete_recordings() -> anyhow::Result<()> {
    match std::fs::remove_dir_all(recordings()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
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

/// Replaces the whole file, for changes and deletes.
pub fn save(entries: &[Entry]) -> anyhow::Result<()> {
    let path = path();
    if entries.is_empty() {
        return Ok(remove(&path)?);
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
        let text = "{\"at_ms\":1,\"text\":\"Hello.\"}\nnot json\n\n{\"at_ms\":2}\n";
        let entries = parse(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].text.as_deref(), Some("Hello."));
        assert_eq!(entries[1].text, None);
    }
}
