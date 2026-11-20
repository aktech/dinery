//! The device key in the macOS Keychain, as the iPhone app keeps it in the
//! iOS Keychain; web/src/device-key.ts moves a key left in web storage here.
//! A generic password: service io.github.aktech.dine, account device-key.

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = "io.github.aktech.dine";
const ACCOUNT: &str = "device-key";
/// errSecItemNotFound: no key kept yet.
const NOT_FOUND: i32 = -25300;

#[tauri::command]
pub fn keychain_get() -> Result<Option<String>, String> {
    match get_generic_password(SERVICE, ACCOUNT) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "the Keychain holds a damaged device key".into()),
        Err(e) if e.code() == NOT_FOUND => Ok(None),
        Err(e) => Err(format!("Keychain: {e}")),
    }
}

#[tauri::command]
pub fn keychain_set(secret: String) -> Result<(), String> {
    set_generic_password(SERVICE, ACCOUNT, secret.as_bytes()).map_err(|e| format!("Keychain: {e}"))
}

#[tauri::command]
pub fn keychain_remove() -> Result<(), String> {
    match delete_generic_password(SERVICE, ACCOUNT) {
        Err(e) if e.code() != NOT_FOUND => Err(format!("Keychain: {e}")),
        _ => Ok(()),
    }
}
