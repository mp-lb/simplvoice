//! Where simplvoice keeps its files: settings in the config folder
//! (~/.config/simplvoice on Linux), models, history and recordings in the
//! data folder (~/.local/share/simplvoice).

use std::path::PathBuf;

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

pub fn config() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| home().join(".config"))
        .join("simplvoice")
}

pub fn data() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| home().join(".local/share"))
        .join("simplvoice")
}
