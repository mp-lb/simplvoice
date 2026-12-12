//! User settings in ~/.config/simplvoice/config.toml. The keyboard shortcut
//! and start-at-login live in GNOME's own settings, not here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Id of the model in [`crate::models::CATALOG`] used for dictation.
    pub model: String,
    /// Whether to keep past dictations, see [`crate::history`].
    pub history: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: crate::models::DEFAULT_MODEL.to_string(),
            history: true,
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
