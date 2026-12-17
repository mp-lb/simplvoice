//! Keep Tauri's signed download. Its stock RPM installer retries even a
//! rejected transaction through sudo, so use one polkit request instead.
use std::process::Command;
use tauri::{Manager, Resource, ResourceId, Webview};
use tauri_plugin_updater::Update;

struct Package(Vec<u8>);
impl Resource for Package {}

#[tauri::command]
pub async fn download_rpm(webview: Webview, rid: ResourceId) -> Result<ResourceId, String> {
    let update = webview
        .resources_table()
        .get::<Update>(rid)
        .map_err(|e| e.to_string())?;
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    Ok(webview.resources_table().add(Package(bytes)))
}

#[tauri::command]
pub async fn install_rpm(webview: Webview, rid: ResourceId) -> Result<(), String> {
    let package = webview
        .resources_table()
        .get::<Package>(rid)
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || install(&package.0))
        .await
        .map_err(|e| e.to_string())?
}

fn install(bytes: &[u8]) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("simplvoice.rpm");
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    // ArcNet installs the same app-scoped verifier for Tauri and Electron.
    let status = Command::new("/bin/sh")
        .arg("/usr/lib/simplvoice/maplab-rpm/install.sh")
        .arg(&path)
        .status()
        .map_err(|_| "Cannot start the RPM installer. See mplb.dev/linux.html")?;
    outcome(status.code())
}

fn outcome(code: Option<i32>) -> Result<(), String> {
    match code {
        Some(0) => Ok(()),
        Some(11) => Err("RPM verification failed. Get a fresh download from MAP Lab.".into()),
        Some(12) => Err("Cannot start system authorization. See mplb.dev/linux.html".into()),
        Some(126) => Err("Update cancelled.".into()),
        Some(127) => Err("Authorization denied. Check your permissions.".into()),
        _ => Err(
            "RPM installation failed. Check dependencies and signatures at mplb.dev/linux.html."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_restart_on_success() {
        assert!(outcome(Some(0)).is_ok());
        assert!(outcome(Some(126)).unwrap_err().contains("cancelled"));
        for code in [None, Some(1), Some(10), Some(11), Some(12), Some(127)] {
            assert!(outcome(code).is_err());
        }
    }
}
