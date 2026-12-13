//! API keys, kept in the login Keychain, never in the config file.

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = crate::APP_ID;

/// The key stored under `name`, if there is one.
pub fn get(name: &str) -> Option<String> {
    let key = String::from_utf8(get_generic_password(SERVICE, name).ok()?).ok()?;
    (!key.is_empty()).then_some(key)
}

/// Stores `key` under `name`, or removes it when empty. The Keychain shows
/// items by service and account, so the label isn't used.
pub fn set(name: &str, key: &str, _label: &str) -> anyhow::Result<()> {
    let key = key.trim();
    if key.is_empty() {
        if get(name).is_some() {
            delete_generic_password(SERVICE, name)?;
        }
        return Ok(());
    }
    set_generic_password(SERVICE, name, key.as_bytes())?;
    Ok(())
}
