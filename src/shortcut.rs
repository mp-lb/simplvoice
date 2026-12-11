//! The global shortcut, as a GNOME custom keyboard shortcut that runs
//! `simplvoice toggle`. Wayland doesn't let apps grab keys themselves, and
//! this is the same entry Settings › Keyboard › Custom Shortcuts edits.

use gtk::gio;
use gtk::prelude::*;

const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ENTRY_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/simplvoice/";

fn list() -> Option<gio::Settings> {
    let source = gio::SettingsSchemaSource::default()?;
    source.lookup(LIST_SCHEMA, true)?;
    source.lookup(ENTRY_SCHEMA, true)?;
    Some(gio::Settings::new(LIST_SCHEMA))
}

fn entry(path: &str) -> gio::Settings {
    gio::Settings::with_path(ENTRY_SCHEMA, path)
}

fn paths(list: &gio::Settings) -> Vec<String> {
    list.strv("custom-keybindings")
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Whether this desktop supports GNOME custom shortcuts at all.
pub fn supported() -> bool {
    list().is_some()
}

/// The current accelerator, e.g. "<Super>space" or "F19".
pub fn get() -> Option<String> {
    let list = list()?;
    if !paths(&list).iter().any(|p| p == PATH) {
        return None;
    }
    let binding = entry(PATH).string("binding").to_string();
    (!binding.is_empty()).then_some(binding)
}

pub fn set(accelerator: &str) -> anyhow::Result<()> {
    let list = list().ok_or_else(|| anyhow::anyhow!("GNOME custom shortcuts aren't available"))?;
    let exe = std::env::current_exe()?;
    let settings = entry(PATH);
    settings.set_string("name", "simplvoice dictation")?;
    settings.set_string("command", &format!("{} toggle", exe.display()))?;
    settings.set_string("binding", accelerator)?;
    let mut all = paths(&list);
    if !all.iter().any(|p| p == PATH) {
        all.push(PATH.to_string());
        list.set_strv(
            "custom-keybindings",
            all.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
    }
    gio::Settings::sync();
    Ok(())
}

pub fn clear() -> anyhow::Result<()> {
    let Some(list) = list() else { return Ok(()) };
    let settings = entry(PATH);
    for key in ["name", "command", "binding"] {
        settings.reset(key);
    }
    let rest: Vec<String> = paths(&list).into_iter().filter(|p| p != PATH).collect();
    list.set_strv(
        "custom-keybindings",
        rest.iter().map(String::as_str).collect::<Vec<_>>(),
    )?;
    gio::Settings::sync();
    Ok(())
}

/// Names of other custom shortcuts bound to the same keys.
pub fn conflicts(accelerator: &str) -> Vec<String> {
    let Some(list) = list() else {
        return Vec::new();
    };
    let wanted = gtk::accelerator_parse(accelerator);
    paths(&list)
        .iter()
        .filter(|p| *p != PATH)
        .map(|p| entry(p))
        .filter(|s| {
            wanted.is_some() && gtk::accelerator_parse(s.string("binding").as_str()) == wanted
        })
        .map(|s| s.string("name").to_string())
        .collect()
}

/// A readable label such as "Super+Space".
pub fn label(accelerator: &str) -> String {
    match gtk::accelerator_parse(accelerator) {
        Some((key, mods)) => gtk::accelerator_get_label(key, mods).to_string(),
        None => accelerator.to_string(),
    }
}
