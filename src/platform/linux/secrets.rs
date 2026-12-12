//! API keys, kept in GNOME Keyring (the Secret Service) with secret-tool,
//! never in the config file.

use std::io::Write;
use std::process::{Command, Stdio};

const SERVICE: &str = crate::APP_ID;

/// The key stored under `name`, if there is one.
pub fn get(name: &str) -> Option<String> {
    let output = Command::new("secret-tool")
        .args(["lookup", "service", SERVICE, "key", name])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let key = String::from_utf8(output.stdout).ok()?;
    let key = key.trim();
    (output.status.success() && !key.is_empty()).then(|| key.to_string())
}

/// Stores `key` under `name`, or removes it when empty.
pub fn set(name: &str, key: &str, label: &str) -> anyhow::Result<()> {
    let key = key.trim();
    let mut command = Command::new("secret-tool");
    if key.is_empty() {
        command.args(["clear", "service", SERVICE, "key", name]);
        let status = command.status()?;
        anyhow::ensure!(status.success(), "secret-tool exited with {status}");
        return Ok(());
    }
    let mut child = command
        .args(["store", "--label", label, "service", SERVICE, "key", name])
        .stdin(Stdio::piped())
        .spawn()?;
    child.stdin.take().unwrap().write_all(key.as_bytes())?;
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "secret-tool exited with {status}");
    Ok(())
}
