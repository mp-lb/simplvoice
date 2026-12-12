//! Words the model gets wrong, kept in ~/.config/simplvoice/dictionary.json.
//! Whisper gets them as hints while it listens (see [`hints`]), and every
//! dictation has them applied before it reaches the clipboard. The file
//! is also the import and export format, a JSON array of entries:
//!
//! - `{"word": "ArcNet"}`: always spelled like this, whatever its case.
//! - `{"from": "Arknet", "to": "ArcNet"}`: replaced, keeping a capital first
//!   letter at the start of a sentence.
//! - `{"from": "my email", "to": "hi@example.com", "snippet": true}`:
//!   replaced exactly as written, for text you insert by voice.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Entry {
    Word {
        word: String,
    },
    Replacement {
        /// What the model writes. Matched as whole words, ignoring case.
        from: String,
        /// What to write instead.
        to: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        snippet: bool,
    },
}

impl Entry {
    /// An entry that writes `to`, replacing `from` if given (a word
    /// otherwise). Trims both; `None` if `to` is empty.
    pub fn new(from: &str, to: &str, snippet: bool) -> Option<Self> {
        let (from, to) = (from.trim(), to.trim());
        if to.is_empty() {
            None
        } else if from.is_empty() || (!snippet && from.to_lowercase() == to.to_lowercase()) {
            Some(Self::Word {
                word: to.to_string(),
            })
        } else {
            Some(Self::Replacement {
                from: from.to_string(),
                to: to.to_string(),
                snippet,
            })
        }
    }

    /// What it matches: the replaced phrase, or the word itself.
    pub fn from(&self) -> &str {
        match self {
            Self::Word { word } => word,
            Self::Replacement { from, .. } => from,
        }
    }

    /// What it writes.
    pub fn to(&self) -> &str {
        match self {
            Self::Word { word } => word,
            Self::Replacement { to, .. } => to,
        }
    }

    pub fn is_snippet(&self) -> bool {
        matches!(self, Self::Replacement { snippet: true, .. })
    }

    fn key(&self) -> String {
        self.from().to_lowercase()
    }

    /// Cleans it up as [`Entry::new`] does.
    fn normalized(&self) -> Option<Self> {
        match self {
            Self::Word { word } => Self::new("", word, false),
            Self::Replacement { from, to, snippet } => Self::new(from, to, *snippet),
        }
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
        let Some(entry) = entry.normalized() else {
            continue;
        };
        entries.retain(|e| e.key() != entry.key());
        entries.push(entry);
    }
    entries.sort_by_key(Entry::key);
    entries
}

/// The words to expect, as a prompt for Whisper: each word and replacement
/// target once, in a sentence it reads as something said before. Snippets
/// aren't words to recognise, so they're left out. `None` if there are none.
pub fn hints(entries: &[Entry]) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    let terms: Vec<&str> = entries
        .iter()
        .filter(|e| !e.is_snippet())
        .map(Entry::to)
        .filter(|to| seen.insert(to.to_lowercase()))
        .collect();
    (!terms.is_empty()).then(|| format!("Glossary: {}.", terms.join(", ")))
}

/// The dictionary as lines for an LLM's prompt: each word, with what the
/// model writes instead if it gets it wrong. `None` if it's empty.
pub fn glossary(entries: &[Entry]) -> Option<String> {
    let lines: Vec<String> = entries
        .iter()
        .map(|e| match e {
            Entry::Word { word } => format!("- {word}"),
            Entry::Replacement {
                from,
                to,
                snippet: false,
            } => format!("- {to} (may be transcribed as \"{from}\")"),
            Entry::Replacement { from, to, .. } => {
                format!("- When the speaker says \"{from}\", write: {to}")
            }
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Replaces every whole-word match of an entry's `from`, ignoring case.
/// Longer phrases win over shorter ones that start at the same place. A
/// capitalised match keeps its capital unless the entry is a snippet.
pub fn apply(text: &str, entries: &[Entry]) -> String {
    if entries.is_empty() {
        return text.to_string();
    }
    let mut by_length: Vec<&Entry> = entries.iter().collect();
    by_length.sort_by_key(|e| std::cmp::Reverse(e.from().chars().count()));

    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut after_word = false;
    while let Some(c) = rest.chars().next() {
        let matched = (!after_word)
            .then(|| {
                by_length.iter().find_map(|entry| {
                    let len = match_len(rest, entry.from())?;
                    let next = rest[len..].chars().next();
                    (!next.is_some_and(char::is_alphanumeric)).then_some((entry, len))
                })
            })
            .flatten();
        match matched {
            Some((entry, len)) => {
                out.push_str(&written(entry, &rest[..len]));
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

/// What an entry writes in place of `matched`.
fn written(entry: &Entry, matched: &str) -> String {
    let to = entry.to();
    let mut chars = to.chars();
    let capitalise = !entry.is_snippet()
        && matched.chars().next().is_some_and(char::is_uppercase)
        && chars.clone().next().is_some_and(char::is_lowercase);
    match chars.next() {
        Some(first) if capitalise => first.to_uppercase().chain(chars).collect(),
        _ => to.to_string(),
    }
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

    fn entries(list: &[(&str, &str, bool)]) -> Vec<Entry> {
        merge(
            Vec::new(),
            list.iter()
                .filter_map(|(from, to, snippet)| Entry::new(from, to, *snippet)),
        )
    }

    #[test]
    fn replaces_whole_words_ignoring_case() {
        let dict = entries(&[("simple voice", "simplvoice", false), ("cat", "dog", false)]);
        assert_eq!(
            apply("Simple voice is great. Concatenate the cat!", &dict),
            "Simplvoice is great. Concatenate the dog!"
        );
    }

    #[test]
    fn prefers_longer_phrases() {
        let dict = entries(&[("map", "MAP", false), ("map lab", "MAP Lab", false)]);
        assert_eq!(apply("map lab and a map", &dict), "MAP Lab and a MAP");
    }

    #[test]
    fn words_fix_spelling_but_keep_a_sentence_capital() {
        let dict = entries(&[("", "ArcNet", false), ("", "sync", false)]);
        assert_eq!(
            apply("Sync with arcnet. ARCNET syncs.", &dict),
            "Sync with ArcNet. ArcNet syncs."
        );
    }

    #[test]
    fn snippets_are_written_exactly() {
        let dict = entries(&[("my email", "hi@example.com", true)]);
        assert_eq!(apply("My email, please.", &dict), "hi@example.com, please.");
    }

    #[test]
    fn hints_list_each_term_once_without_snippets() {
        let dict = entries(&[
            ("", "ArcNet", false),
            ("Arknet", "ArcNet", false),
            ("cue", "queue", false),
            ("my email", "hi@example.com", true),
        ]);
        assert_eq!(hints(&dict).as_deref(), Some("Glossary: ArcNet, queue."));
        assert_eq!(hints(&[]), None);
    }

    #[test]
    fn new_makes_words_when_nothing_is_replaced() {
        assert_eq!(
            Entry::new(" ", "Zod", false),
            Some(Entry::Word { word: "Zod".into() })
        );
        assert_eq!(
            Entry::new("zod", "Zod", false),
            Some(Entry::Word { word: "Zod".into() })
        );
        assert_eq!(Entry::new("zod", " ", false), None);
    }

    #[test]
    fn merge_replaces_same_from_and_drops_empty() {
        let dict = merge(
            entries(&[("Foo", "a", false), ("bar", "b", false)]),
            [
                Entry::Word { word: "foo".into() },
                Entry::Word { word: " ".into() },
            ],
        );
        assert_eq!(dict, entries(&[("bar", "b", false), ("", "foo", false)]));
    }

    #[test]
    fn reads_and_writes_every_kind() {
        let json = r#"[
  {
    "word": "ArcNet"
  },
  {
    "from": "Arknet",
    "to": "ArcNet"
  },
  {
    "from": "my email",
    "to": "hi@example.com",
    "snippet": true
  }
]
"#;
        let path =
            std::env::temp_dir().join(format!("simplvoice-dict-{}.json", std::process::id()));
        std::fs::write(&path, json).unwrap();
        let dict = read(&path).unwrap();
        assert_eq!(dict.len(), 3);
        write(&path, &dict).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), json);
        let _ = std::fs::remove_file(path);
    }
}
