#[cfg(feature = "keyring")]
use keyring::Entry;

#[cfg(feature = "keyring")]
const SERVICE: &str = "cyber-buddy";
#[cfg(feature = "keyring")]
const USER: &str = "llm_api_key";

#[cfg(feature = "keyring")]
pub fn save_api_key(key: &str) -> bool {
    if key.trim().is_empty() {
        if let Ok(entry) = Entry::new(SERVICE, USER) {
            let _ = entry.delete_credential();
        }
        return true;
    }
    let Ok(entry) = Entry::new(SERVICE, USER) else {
        return false;
    };
    entry.set_password(key).is_ok()
}

#[cfg(not(feature = "keyring"))]
pub fn save_api_key(_key: &str) -> bool {
    false
}

#[cfg(feature = "keyring")]
pub fn load_api_key() -> Option<String> {
    let entry = Entry::new(SERVICE, USER).ok()?;
    let pw = entry.get_password().ok()?;
    if pw.is_empty() { None } else { Some(pw) }
}

#[cfg(not(feature = "keyring"))]
pub fn load_api_key() -> Option<String> {
    None
}
