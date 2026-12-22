//! User settings in ~/.config/simplvoice/config.toml. The keyboard shortcut
//! and start-at-login live in the desktop's own settings, and API keys in its
//! keyring (see [`crate::platform`]), not here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// What transcribes dictation: the id of a model in
    /// [`super::models::CATALOG`], or [`super::cloud::OPENROUTER`] or
    /// [`super::cloud::ENDPOINT`].
    pub model: String,
    /// Whether to keep past dictations, see [`super::history`].
    pub history: bool,
    pub openrouter: OpenRouter,
    pub endpoint: Endpoint,
    pub cleanup: Cleanup,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: super::models::DEFAULT_MODEL.to_string(),
            history: true,
            openrouter: OpenRouter::default(),
            endpoint: Endpoint::default(),
            cleanup: Cleanup::default(),
        }
    }
}

/// Models used on OpenRouter.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenRouter {
    /// A dedicated speech model takes precedence over the audio chat model.
    pub speech_model: Option<String>,
    /// Remember the user's custom ID when switching to a preset.
    pub custom_speech_model: String,
    /// An audio chat model, retained when trying dedicated speech models.
    pub transcription_model: String,
    /// A text model, for cleanup.
    pub cleanup_model: String,
}

impl Default for OpenRouter {
    fn default() -> Self {
        Self {
            speech_model: None,
            custom_speech_model: String::new(),
            transcription_model: "google/gemini-3.8-flash".into(),
            cleanup_model: "anthropic/claude-haiku-5.5".into(),
        }
    }
}

/// An OpenAI-compatible speech-to-text API (`POST {url}/audio/transcriptions`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Endpoint {
    pub url: String,
    pub model: String,
}

impl Default for Endpoint {
    fn default() -> Self {
        Self {
            url: "https://api.groq.com/openai/v1".into(),
            model: "whisper-large-v3-turbo".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CleanupLevel {
    #[default]
    Strict,
    Intent,
    Clarity,
}

/// Cleaning up each dictation with an LLM on OpenRouter.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cleanup {
    pub enabled: bool,
    pub level: CleanupLevel,
    /// The user's own instructions, added to what cleanup always does.
    /// Empty for none.
    pub instructions: String,
}

fn path() -> PathBuf {
    super::paths::config().join("config.toml")
}

impl Config {
    pub fn load() -> Self {
        match std::fs::read_to_string(path()) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                log::warn!("ignoring unreadable config: {e}");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = path();
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_cleanup_settings_default_to_strict_and_save_new_levels() {
        let mut config: Config =
            toml::from_str("[cleanup]\nenabled = true\ninstructions = 'UK'").unwrap();
        assert!(config.cleanup.enabled);
        assert_eq!(config.cleanup.instructions, "UK");
        assert_eq!(config.cleanup.level, CleanupLevel::Strict);
        config.cleanup.level = CleanupLevel::Intent;
        let saved = toml::to_string(&config).unwrap();
        assert_eq!(
            toml::from_str::<Config>(&saved).unwrap().cleanup.level,
            CleanupLevel::Intent
        );
    }
}
