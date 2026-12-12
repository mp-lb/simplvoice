//! Words and phrases the model gets wrong, and how to write them, kept in
//! ~/.config/simplvoice/dictionary.json. Each dictation has them replaced
//! before it reaches the clipboard. The file is also the import and export
//! format: a JSON array of `{"from": "...", "to": "..."}`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// What the model writes. Matched as whole words, ignoring case.
    pub from: String,
    /// What to write instead.
    pub to: String,
}

impl Entry {
    /// Trims both sides; `None` if either is empty.
    pub fn new(from: &str, to: &str) -> Option<Self> {
        let (from, to) = (from.trim(), to.trim());
        (!from.is_empty() && !to.is_empty()).then(|| Self {
            from: from.to_string(),
            to: to.to_string(),
        })
    }

    fn key(&self) -> String {
        self.from.to_lowercase()
    }
}

fn path() -> PathBuf {
    gtk::glib::user_config_dir()
        .join("simplvoice")
        .join("dictionary.json")
}

/// The saved entries, sorted. Missing or unreadable means none.
pub fn load() -> Vec<Entry> {
    match read(&path()) {
        Ok(entries) => entries,
        Err(e) => {
            if path().exists() {
                log::warn!("ignoring unreadable dictionary: {e}");
            }
            Vec::new()
        }
    }
}

pub fn save(entries: &[Entry]) -> anyhow::Result<()> {
    write(&path(), entries)
}

/// Reads entries from a JSON file, dropping empty ones and keeping the last
/// of any with the same `from`.
pub fn read(path: &Path) -> anyhow::Result<Vec<Entry>> {
    let entries: Vec<Entry> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    Ok(merge(Vec::new(), entries))
}

pub fn write(path: &Path, entries: &[Entry]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(entries)? + "\n")?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// Adds `new` to `entries`, replacing any with the same `from`, and sorts.
pub fn merge(mut entries: Vec<Entry>, new: impl IntoIterator<Item = Entry>) -> Vec<Entry> {
    for entry in new {
        let Some(entry) = Entry::new(&entry.from, &entry.to) else {
            continue;
        };
        entries.retain(|e| e.key() != entry.key());
        entries.push(entry);
    }
    entries.sort_by_key(Entry::key);
    entries
}

/// Replaces every whole-word match of an entry's `from`, ignoring case.
/// Longer phrases win over shorter ones that start at the same place.
pub fn apply(text: &str, entries: &[Entry]) -> String {
    if entries.is_empty() {
        return text.to_string();
    }
    let mut by_length: Vec<&Entry> = entries.iter().collect();
    by_length.sort_by_key(|e| std::cmp::Reverse(e.from.chars().count()));

    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut after_word = false;
    while let Some(c) = rest.chars().next() {
        let matched = (!after_word)
            .then(|| {
                by_length.iter().find_map(|entry| {
                    let len = match_len(rest, &entry.from)?;
                    let next = rest[len..].chars().next();
                    (!next.is_some_and(char::is_alphanumeric)).then_some((entry, len))
                })
            })
            .flatten();
        match matched {
            Some((entry, len)) => {
                out.push_str(&entry.to);
                rest = &rest[len..];
                after_word = true;
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
                after_word = c.is_alphanumeric();
            }
        }
    }
    out
}

/// The byte length of `pattern` at the start of `text`, ignoring case.
fn match_len(text: &str, pattern: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for p in pattern.chars() {
        let (_, c) = chars.next()?;
        if !c.to_lowercase().eq(p.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(i, _)| i))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(pairs: &[(&str, &str)]) -> Vec<Entry> {
        merge(
            Vec::new(),
            pairs.iter().filter_map(|(from, to)| Entry::new(from, to)),
        )
    }

    #[test]
    fn replaces_whole_words_ignoring_case() {
        let dict = entries(&[("simple voice", "simplvoice"), ("cat", "dog")]);
        assert_eq!(
            apply("Simple voice is great. Concatenate the cat!", &dict),
            "simplvoice is great. Concatenate the dog!"
        );
    }

    #[test]
    fn prefers_longer_phrases() {
        let dict = entries(&[("map", "MAP"), ("map lab", "MAP Lab")]);
        assert_eq!(apply("map lab and a map", &dict), "MAP Lab and a MAP");
    }

    #[test]
    fn merge_replaces_same_from_and_drops_empty() {
        let dict = merge(
            entries(&[("Foo", "a"), ("bar", "b")]),
            [
                Entry {
                    from: "foo".into(),
                    to: "c".into(),
                },
                Entry {
                    from: " ".into(),
                    to: "x".into(),
                },
            ],
        );
        assert_eq!(dict, entries(&[("bar", "b"), ("foo", "c")]));
    }

    #[test]
    fn round_trips_through_a_file() {
        let path =
            std::env::temp_dir().join(format!("simplvoice-dict-{}.json", std::process::id()));
        let dict = entries(&[("simple voice", "simplvoice")]);
        write(&path, &dict).unwrap();
        assert_eq!(read(&path).unwrap(), dict);
        let _ = std::fs::remove_file(path);
    }
}
