//! Lectura de valores sueltos del registro.

/// Texto de `HKEY_CURRENT_USER\\<key>` › `name`, si existe y no está vacío.
#[cfg(windows)]
pub fn user_string(key: &str, name: &str) -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(key, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(name))
        .ok()
        .filter(|v| !v.trim().is_empty())
}

#[cfg(not(windows))]
pub fn user_string(_key: &str, _name: &str) -> Option<String> {
    None
}
