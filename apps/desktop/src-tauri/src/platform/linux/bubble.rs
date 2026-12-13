//! The recording bubble: a GNOME Shell extension (in data/gnome-shell) that
//! shows a level meter while recording, then the result. GNOME doesn't let
//! apps draw overlays, so it has to live in the shell. simplvoice carries
//! the extension's files and installs them for the user.

use gio::glib::{self, Variant, VariantDict};
use gio::prelude::*;
use serde::Serialize;
use std::path::PathBuf;

const UUID: &str = "simplvoice-bubble@mp-lb.dev";
const SHELL_SCHEMA: &str = "org.gnome.shell";

macro_rules! file {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!(
                "../../../data/gnome-shell/simplvoice-bubble@mp-lb.dev/",
                $name
            )),
        )
    };
}

const FILES: &[(&str, &str)] = &[
    file!("metadata.json"),
    file!("extension.js"),
    file!("bubble.js"),
    file!("bubble.css"),
];

enum Status {
    /// Not GNOME Shell.
    Unsupported,
    Off,
    /// Installed, but GNOME Shell only finds new extensions at login.
    NeedsLogin,
    Running,
    Failed(String),
}

/// The bubble as the window shows it.
#[derive(Serialize)]
pub struct Info {
    pub supported: bool,
    pub on: bool,
    pub text: String,
}

pub fn info() -> Info {
    let status = status();
    Info {
        supported: !matches!(status, Status::Unsupported),
        on: status.is_on(),
        text: status.text(),
    }
}

impl Status {
    fn is_on(&self) -> bool {
        matches!(
            self,
            Status::NeedsLogin | Status::Running | Status::Failed(_)
        )
    }

    fn text(&self) -> String {
        match self {
            Status::Unsupported => "Needs GNOME Shell".into(),
            Status::Off => "Shows a level meter while you record, then the result".into(),
            Status::NeedsLogin => "Log out and back in to start it".into(),
            Status::Running => "Shows a level meter while you record, then the result".into(),
            Status::Failed(e) => format!("GNOME couldn't start it: {e}"),
        }
    }
}

fn dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_default()
        .join("gnome-shell")
        .join("extensions")
        .join(UUID)
}

fn shell_settings() -> Option<gio::Settings> {
    super::settings(SHELL_SCHEMA)
}

fn enabled_in(settings: &gio::Settings) -> bool {
    settings
        .strv("enabled-extensions")
        .iter()
        .any(|s| s == UUID)
}

fn status() -> Status {
    let Some(settings) = shell_settings() else {
        return Status::Unsupported;
    };
    if !enabled_in(&settings) || !dir().is_dir() {
        return Status::Off;
    }
    let Some(info) = shell_info() else {
        return Status::NeedsLogin;
    };
    // GNOME Shell's ExtensionState: 1 is active, 3 an error, 4 out of date.
    match info.lookup::<f64>("state").ok().flatten() {
        Some(1.0) => Status::Running,
        Some(3.0) => Status::Failed(
            info.lookup::<String>("error")
                .ok()
                .flatten()
                .unwrap_or_default(),
        ),
        Some(4.0) => Status::Failed("it doesn't support this version of GNOME".into()),
        _ => Status::NeedsLogin,
    }
}

pub fn enable() -> anyhow::Result<()> {
    let settings =
        shell_settings().ok_or_else(|| anyhow::anyhow!("GNOME Shell isn't available"))?;
    write_files()?;
    let mut enabled: Vec<String> = settings
        .strv("enabled-extensions")
        .iter()
        .map(|s| s.to_string())
        .collect();
    if !enabled.iter().any(|s| s == UUID) {
        enabled.push(UUID.into());
        settings.set_strv(
            "enabled-extensions",
            enabled.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
    }
    let disabled: Vec<String> = settings
        .strv("disabled-extensions")
        .iter()
        .map(|s| s.to_string())
        .filter(|s| s != UUID)
        .collect();
    settings.set_strv(
        "disabled-extensions",
        disabled.iter().map(String::as_str).collect::<Vec<_>>(),
    )?;
    gio::Settings::sync();
    Ok(())
}

pub fn disable() -> anyhow::Result<()> {
    if let Some(settings) = shell_settings() {
        let enabled: Vec<String> = settings
            .strv("enabled-extensions")
            .iter()
            .map(|s| s.to_string())
            .filter(|s| s != UUID)
            .collect();
        settings.set_strv(
            "enabled-extensions",
            enabled.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
        gio::Settings::sync();
    }
    if dir().is_dir() {
        std::fs::remove_dir_all(dir())?;
    }
    Ok(())
}

/// Brings an installed bubble up to date with this build. The extension
/// reloads bubble.js and bubble.css when they change, so this needs no login.
pub fn update() {
    if dir().is_dir()
        && let Err(e) = write_files()
    {
        log::warn!("updating the recording bubble: {e}");
    }
}

fn write_files() -> std::io::Result<()> {
    let dir = dir();
    std::fs::create_dir_all(&dir)?;
    for (name, contents) in FILES {
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(*contents) {
            std::fs::write(path, contents)?;
        }
    }
    Ok(())
}

/// What GNOME Shell knows about the extension, or None if it hasn't seen it.
fn shell_info() -> Option<VariantDict> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let reply = bus
        .call_sync(
            Some("org.gnome.Shell.Extensions"),
            "/org/gnome/Shell/Extensions",
            "org.gnome.Shell.Extensions",
            "GetExtensionInfo",
            Some(&(UUID,).to_variant()),
            Some(glib::VariantTy::new("(a{sv})").unwrap()),
            gio::DBusCallFlags::NONE,
            1000,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let info: Variant = reply.child_value(0);
    (info.n_children() > 0).then(|| VariantDict::new(Some(&info)))
}
