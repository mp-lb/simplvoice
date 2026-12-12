//! User settings in ~/.config/simplvoice/config.toml. The keyboard shortcut
//! and start-at-login live in GNOME's own settings, and API keys in GNOME
//! Keyring (see [`crate::secrets`]), not here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// What transcribes dictation: the id of a model in
    /// [`crate::models::CATALOG`], or [`crate::cloud::OPENROUTER`] or
    /// [`crate::cloud::ENDPOINT`].
    pub model: String,
    /// Whether to keep past dictations, see [`crate::history`].
    pub history: bool,
    pub openrouter: OpenRouter,
    pub endpoint: Endpoint,
    pub cleanup: Cleanup,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: crate::models::DEFAULT_MODEL.to_string(),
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
    /// An audio model, for transcription.
    pub transcription_model: String,
    /// A text model, for cleanup.
    pub cleanup_model: String,
}

impl Default for OpenRouter {
    fn default() -> Self {
        Self {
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

/// Cleaning up each dictation with an LLM on OpenRouter.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cleanup {
    pub enabled: bool,
    pub instructions: String,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            enabled: false,
            instructions: crate::cloud::DEFAULT_INSTRUCTIONS.into(),
        }
    }
}

fn path() -> PathBuf {
    gtk::glib::user_config_dir()
        .join("simplvoice")
        .join("config.toml")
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
