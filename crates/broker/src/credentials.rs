use keyring::Entry;

const SERVICE: &str = "rustchart-oanda";
const DEFAULT_ENTRY: &str = "__default__";
const PRACTICE_ENTRY: &str = "__practice__";
const LIVE_ENTRY: &str = "__live__";

pub struct CredentialStore;

impl CredentialStore {
    pub fn save_token(account_id: &str, token: &str) -> Result<(), String> {
        let entry = Entry::new(SERVICE, account_id).map_err(|e| e.to_string())?;
        entry.set_password(token).map_err(|e| e.to_string())
    }
    pub fn save_default_token(token: &str, practice: bool) -> Result<(), String> {
        let key = if practice { PRACTICE_ENTRY } else { LIVE_ENTRY };
        Self::save_token(key, token)
    }

    pub fn load_token_for_environment(
        account_id: &str,
        practice: bool,
    ) -> Result<Option<String>, String> {
        // Prefer the environment-specific token so a newly entered Practice
        // token can never be shadowed by a stale per-account credential.
        let env_key = if practice { PRACTICE_ENTRY } else { LIVE_ENTRY };
        let env_entry = Entry::new(SERVICE, env_key).map_err(|e| e.to_string())?;
        match env_entry.get_password() {
            Ok(token) => return Ok(Some(token)),
            Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(e.to_string()),
        }

        // Compatibility fallback for tokens saved by older RustChart builds.
        if !account_id.trim().is_empty() {
            let entry = Entry::new(SERVICE, account_id).map_err(|e| e.to_string())?;
            match entry.get_password() {
                Ok(token) => return Ok(Some(token)),
                Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        let legacy = Entry::new(SERVICE, DEFAULT_ENTRY).map_err(|e| e.to_string())?;
        match legacy.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn load_token(account_id: &str) -> Result<Option<String>, String> {
        let entry = Entry::new(SERVICE, account_id).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(t) => Ok(Some(t)),
            Err(keyring::Error::NoEntry) if account_id != DEFAULT_ENTRY => {
                let fallback = Entry::new(SERVICE, DEFAULT_ENTRY).map_err(|e| e.to_string())?;
                match fallback.get_password() {
                    Ok(t) => Ok(Some(t)),
                    Err(keyring::Error::NoEntry) => Ok(None),
                    Err(e) => Err(e.to_string()),
                }
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn delete_token(account_id: &str) -> Result<(), String> {
        for key in [account_id, DEFAULT_ENTRY, PRACTICE_ENTRY, LIVE_ENTRY] {
            let entry = Entry::new(SERVICE, key).map_err(|e| e.to_string())?;
            match entry.delete_password() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    }
}
