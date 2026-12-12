//! The global shortcut, as a GNOME custom keyboard shortcut that runs
//! `simplvoice toggle`. Wayland doesn't let apps grab keys themselves, and
//! this is the same entry Settings › Keyboard › Custom Shortcuts edits.
//! Shortcuts are GTK accelerators, such as "<Super>space" or "F19".

use gio::prelude::*;
use serde::Serialize;

const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ENTRY_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/simplvoice/";

/// The shortcut as the window shows it.
#[derive(Serialize)]
pub struct Info {
    /// Whether this desktop supports GNOME custom shortcuts at all.
    pub supported: bool,
    /// A readable label such as "Super+Space", if one is set.
    pub label: Option<String>,
    /// Names of other custom shortcuts bound to the same keys.
    pub conflicts: Vec<String>,
}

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

pub fn info() -> Info {
    let current = get();
    Info {
        supported: list().is_some(),
        label: current.as_deref().map(label),
        conflicts: current.as_deref().map(conflicts).unwrap_or_default(),
    }
}

/// The current accelerator.
fn get() -> Option<String> {
    let list = list()?;
    if !paths(&list).iter().any(|p| p == PATH) {
        return None;
    }
    let binding = entry(PATH).string("binding").to_string();
    (!binding.is_empty()).then_some(binding)
}

pub fn set(accelerator: &str) -> anyhow::Result<()> {
    let list = list().ok_or_else(|| anyhow::anyhow!("GNOME custom shortcuts aren't available"))?;
    let accelerator = Accelerator::parse(accelerator)
        .ok_or_else(|| anyhow::anyhow!("{accelerator} isn't a shortcut"))?
        .to_string();
    let exe = std::env::current_exe()?;
    let settings = entry(PATH);
    settings.set_string("name", "simplvoice dictation")?;
    settings.set_string("command", &format!("{} toggle", exe.display()))?;
    settings.set_string("binding", &accelerator)?;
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

fn conflicts(accelerator: &str) -> Vec<String> {
    let Some(list) = list() else {
        return Vec::new();
    };
    let Some(wanted) = Accelerator::parse(accelerator) else {
        return Vec::new();
    };
    paths(&list)
        .iter()
        .filter(|p| *p != PATH)
        .map(|p| entry(p))
        .filter(|s| Accelerator::parse(s.string("binding").as_str()).as_ref() == Some(&wanted))
        .map(|s| s.string("name").to_string())
        .collect()
}

fn label(accelerator: &str) -> String {
    match Accelerator::parse(accelerator) {
        Some(accel) => accel.label(),
        None => accelerator.to_string(),
    }
}

/// A GTK accelerator: modifiers and a key name.
#[derive(Debug, PartialEq)]
struct Accelerator {
    /// In the order [`MODIFIERS`] lists them.
    mods: Vec<&'static str>,
    /// A GDK key name such as "space", "a" or "F19", lowercase for letters.
    key: String,
}

/// Modifier names as GTK writes them, with their labels.
const MODIFIERS: [(&str, &str); 4] = [
    ("Control", "Ctrl"),
    ("Shift", "Shift"),
    ("Alt", "Alt"),
    ("Super", "Super"),
];

impl Accelerator {
    fn parse(text: &str) -> Option<Self> {
        let mut rest = text.trim();
        let mut found = Vec::new();
        while let Some(after) = rest.strip_prefix('<') {
            let (name, tail) = after.split_once('>')?;
            let name = match name.to_lowercase().as_str() {
                "control" | "ctrl" | "ctl" | "primary" => "Control",
                "shift" | "shft" => "Shift",
                "alt" | "mod1" => "Alt",
                "super" | "meta" | "hyper" | "mod4" => "Super",
                _ => return None,
            };
            found.push(name);
            rest = tail;
        }
        if rest.is_empty() || rest.contains(['<', '>', ' ']) {
            return None;
        }
        let key = if rest.chars().count() == 1 {
            rest.to_lowercase()
        } else {
            rest.to_string()
        };
        let mods = MODIFIERS
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| found.contains(name))
            .collect();
        Some(Self { mods, key })
    }

    fn label(&self) -> String {
        let mut parts: Vec<String> = self
            .mods
            .iter()
            .filter_map(|m| MODIFIERS.iter().find(|(name, _)| name == m))
            .map(|(_, label)| label.to_string())
            .collect();
        let mut key = self.key.replace('_', " ");
        if let Some(first) = key.get(..1) {
            key = first.to_uppercase() + &key[1..];
        }
        parts.push(key);
        parts.join("+")
    }
}

impl std::fmt::Display for Accelerator {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        for m in &self.mods {
            write!(f, "<{m}>")?;
        }
        write!(f, "{}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::Accelerator;

    #[test]
    fn parses_and_labels() {
        let accel = Accelerator::parse("<Super><Primary>Space").unwrap();
        assert_eq!(accel.to_string(), "<Control><Super>Space");
        assert_eq!(accel.label(), "Ctrl+Super+Space");
        assert_eq!(Accelerator::parse("F19").unwrap().label(), "F19");
        assert_eq!(
            Accelerator::parse("<Ctrl>A"),
            Accelerator::parse("<Control>a")
        );
        assert_eq!(Accelerator::parse("<Bogus>a"), None);
        assert_eq!(Accelerator::parse("<Super>"), None);
    }
}
