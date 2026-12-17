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
    let policy = ["--define", "_pkgverify_level all"];
    let check = Command::new("rpmkeys")
        .args(policy)
        .arg("-Kv")
        .arg(&path)
        .env("LC_ALL", "C")
        .output()
        .map_err(|_| "Cannot run rpmkeys. See mplb.dev/linux.html")?;
    let report = format!(
        "{}\n{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    verify(check.status.success(), &report)?;
    let status = Command::new("pkexec")
        .arg("/usr/bin/rpm")
        .args(policy)
        .arg("-U")
        .arg(&path)
        .status()
        .map_err(|_| "Cannot start system authorization. See mplb.dev/linux.html")?;
    outcome(status.code())
}

fn verify(success: bool, report: &str) -> Result<(), String> {
    if report.contains("NOKEY") {
        return Err("RPM signing key missing. Verify the MAP Lab key at https://mplb.dev/linux.html before trusting it, then retry.".into());
    }
    if !success
        || !report
            .lines()
            .any(|line| line.to_ascii_lowercase().contains("signature") && line.ends_with(": OK"))
    {
        return Err("RPM verification failed. Get a fresh download from MAP Lab.".into());
    }
    Ok(())
}

fn outcome(code: Option<i32>) -> Result<(), String> {
    match code {
        Some(0) => Ok(()),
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
    fn requires_a_verified_signature_and_successful_digests() {
        assert!(
            verify(false, "signature: NOKEY")
                .unwrap_err()
                .contains("key missing")
        );
        assert!(verify(true, "Header SHA256 digest: OK").is_err());
        assert!(verify(false, "signature: OK\nPayload digest: BAD").is_err());
        assert!(verify(true, "Header RSA signature, key fingerprint: 1234: OK").is_ok());
    }

    #[test]
    fn only_restart_on_success() {
        assert!(outcome(Some(0)).is_ok());
        assert!(outcome(Some(126)).unwrap_err().contains("cancelled"));
        for code in [None, Some(1), Some(127)] {
            assert!(outcome(code).is_err());
        }
    }
}
