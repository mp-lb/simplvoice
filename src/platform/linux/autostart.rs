//! Start at login, through an XDG autostart entry that launches simplvoice
//! in the background, so the model is loaded before the first dictation.

use std::path::PathBuf;

fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_default()
        .join("autostart")
        .join(format!("{}.desktop", crate::APP_ID))
}

pub fn enabled() -> bool {
    path().is_file()
}

pub fn set(enabled: bool) -> anyhow::Result<()> {
    let path = path();
    if !enabled {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(
        path,
        format!(
            "[Desktop Entry]\nType=Application\nName=simplvoice\nComment=Local voice dictation\nExec={} --background\nIcon={}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
            exe.display(),
            crate::APP_ID,
        ),
    )?;
    Ok(())
}
