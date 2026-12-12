//! Tidying what the model writes.

/// Tidies model output: trims it and drops Whisper's markers for silence
/// such as "[BLANK_AUDIO]" or "(silence)", and output with no letters or
/// digits, such as "-", which is never something said.
pub fn clean(text: &str) -> String {
    let text = text.trim();
    let is_marker = |s: &str| {
        (s.starts_with('[') && s.ends_with(']')) || (s.starts_with('(') && s.ends_with(')'))
    };
    if is_marker(text) || !text.chars().any(char::is_alphanumeric) {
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
        assert_eq!(clean(" - "), "");
        assert_eq!(clean("..."), "");
        assert_eq!(clean("  Hello there. "), "Hello there.");
    }
}
