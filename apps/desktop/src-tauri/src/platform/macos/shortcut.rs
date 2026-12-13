//! The global shortcut, registered with macOS while simplvoice runs. The
//! window sends GTK accelerators such as "<Super>space" (Super is Command),
//! the same as on GNOME, and the choice is kept in the settings folder.
//! Pressing it toggles dictation through the control socket, as
//! `simplvoice toggle` does.

use serde::Serialize;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// The shortcut as the window shows it.
#[derive(Serialize)]
pub struct Info {
    /// Always true: any Mac can have one.
    pub supported: bool,
    /// A readable label such as "⌘Space", if one is set.
    pub label: Option<String>,
    /// macOS doesn't say which other apps use the same keys.
    pub conflicts: Vec<String>,
}

fn file() -> PathBuf {
    super::settings_dir().join("shortcut")
}

/// The saved accelerator.
fn get() -> Option<String> {
    let accelerator = std::fs::read_to_string(file()).ok()?;
    let accelerator = accelerator.trim();
    (!accelerator.is_empty()).then(|| accelerator.to_string())
}

pub fn info() -> Info {
    Info {
        supported: true,
        label: get()
            .as_deref()
            .and_then(parse)
            .map(|(mods, key)| label(&mods, &key)),
        conflicts: Vec::new(),
    }
}

/// Adds the global shortcut plugin and registers the saved shortcut.
pub fn start(app: &AppHandle) -> anyhow::Result<()> {
    app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|_app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    // Off the main thread: the control socket answers from
                    // its own thread.
                    std::thread::spawn(|| {
                        if let Err(e) = crate::control::send("toggle") {
                            log::warn!("shortcut: {e}");
                        }
                    });
                }
            })
            .build(),
    )?;
    if let Some(accelerator) = get()
        && let Err(e) = register(app, &accelerator)
    {
        log::warn!("registering the shortcut {accelerator}: {e}");
    }
    Ok(())
}

pub fn set(accelerator: &str) -> anyhow::Result<()> {
    let app = super::app().ok_or_else(|| anyhow::anyhow!("simplvoice isn't running"))?;
    register(app, accelerator)?;
    std::fs::create_dir_all(super::settings_dir())?;
    std::fs::write(file(), accelerator)?;
    Ok(())
}

pub fn clear() -> anyhow::Result<()> {
    if let Some(app) = super::app() {
        app.global_shortcut().unregister_all()?;
    }
    if file().exists() {
        std::fs::remove_file(file())?;
    }
    Ok(())
}

/// Replaces the registered shortcut with `accelerator`.
fn register(app: &AppHandle, accelerator: &str) -> anyhow::Result<()> {
    let (mods, key) =
        parse(accelerator).ok_or_else(|| anyhow::anyhow!("macOS can't use {accelerator}"))?;
    let shortcut: Shortcut = mods
        .iter()
        .map(|m| m.as_str())
        .chain([key.as_str()])
        .collect::<Vec<_>>()
        .join("+")
        .parse()?;
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all()?;
    shortcuts
        .register(shortcut)
        .map_err(|e| anyhow::anyhow!("{e}. Another app may use these keys."))?;
    Ok(())
}

/// A GTK accelerator's modifiers and key, in the names the global shortcut
/// plugin takes, such as (["Super"], "Space").
fn parse(accelerator: &str) -> Option<(Vec<String>, String)> {
    let mut mods = Vec::new();
    let mut rest = accelerator;
    while let Some(after) = rest.strip_prefix('<') {
        let (name, tail) = after.split_once('>')?;
        mods.push(
            match name {
                "Control" | "Primary" => "Control",
                "Shift" => "Shift",
                "Alt" => "Alt",
                "Super" | "Meta" => "Super",
                _ => return None,
            }
            .to_string(),
        );
        rest = tail;
    }
    Some((mods, key(rest)?))
}

/// A GDK key name as the plugin spells it.
fn key(gdk: &str) -> Option<String> {
    let named = match gdk {
        "space" => "Space",
        "Return" => "Enter",
        "KP_Enter" => "NumpadEnter",
        "Tab" => "Tab",
        "BackSpace" => "Backspace",
        "Delete" => "Delete",
        "Insert" => "Insert",
        "Home" => "Home",
        "End" => "End",
        "Page_Up" => "PageUp",
        "Page_Down" => "PageDown",
        "Up" => "ArrowUp",
        "Down" => "ArrowDown",
        "Left" => "ArrowLeft",
        "Right" => "ArrowRight",
        "minus" => "Minus",
        "equal" => "Equal",
        "bracketleft" => "BracketLeft",
        "bracketright" => "BracketRight",
        "semicolon" => "Semicolon",
        "apostrophe" => "Quote",
        "grave" => "Backquote",
        "backslash" => "Backslash",
        "comma" => "Comma",
        "period" => "Period",
        "slash" => "Slash",
        "Pause" => "Pause",
        "Scroll_Lock" => "ScrollLock",
        "Print" => "PrintScreen",
        "Escape" => "Escape",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    if let Some(digit) = gdk.strip_prefix("KP_").filter(|d| is_digit(d)) {
        return Some(format!("Numpad{digit}"));
    }
    if gdk.len() == 1 && gdk.chars().all(|c| c.is_ascii_alphabetic()) {
        return Some(format!("Key{}", gdk.to_ascii_uppercase()));
    }
    if is_digit(gdk) {
        return Some(format!("Digit{gdk}"));
    }
    if gdk
        .strip_prefix('F')
        .is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)))
    {
        return Some(gdk.into());
    }
    None
}

fn is_digit(text: &str) -> bool {
    text.len() == 1 && text.chars().all(|c| c.is_ascii_digit())
}

/// The shortcut as macOS writes it, such as "⌃⇧Space".
fn label(mods: &[String], key: &str) -> String {
    let mut label: String = ["Control", "Alt", "Shift", "Super"]
        .iter()
        .zip(["⌃", "⌥", "⇧", "⌘"])
        .filter(|(name, _)| mods.iter().any(|m| m == *name))
        .map(|(_, symbol)| symbol)
        .collect();
    let key = key
        .strip_prefix("Key")
        .or_else(|| key.strip_prefix("Digit"))
        .unwrap_or(key);
    label.push_str(match key {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Enter" => "↩",
        "Backspace" => "⌫",
        "Escape" => "⎋",
        "Tab" => "⇥",
        other => other,
    });
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gtk_accelerators() {
        assert_eq!(
            parse("<Control><Shift>space"),
            Some((vec!["Control".into(), "Shift".into()], "Space".into()))
        );
        assert_eq!(
            parse("<Super>d"),
            Some((vec!["Super".into()], "KeyD".into()))
        );
        assert_eq!(parse("F19"), Some((vec![], "F19".into())));
        assert_eq!(parse("KP_5"), Some((vec![], "Numpad5".into())));
        assert_eq!(parse("<Hyper>a"), None);
    }

    #[test]
    fn labels_like_macos() {
        let (mods, key) = parse("<Super><Shift>space").unwrap();
        assert_eq!(label(&mods, &key), "⇧⌘Space");
        let (mods, key) = parse("<Control>1").unwrap();
        assert_eq!(label(&mods, &key), "⌃1");
    }
}
