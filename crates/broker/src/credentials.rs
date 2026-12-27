use keyring::Entry;

const SERVICE: &str = "rustchart-oanda";

pub struct CredentialStore;

impl CredentialStore {
    pub fn save_token(account_id: &str, token: &str) -> Result<(), String> {
        let entry = Entry::new(SERVICE, account_id).map_err(|e| e.to_string())?;
        entry.set_password(token).map_err(|e| e.to_string())
    }
    pub fn load_token(account_id: &str) -> Result<Option<String>, String> {
        let entry = Entry::new(SERVICE, account_id).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(t) => Ok(Some(t)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn delete_token(account_id: &str) -> Result<(), String> {
        let entry = Entry::new(SERVICE, account_id).map_err(|e| e.to_string())?;
        match entry.delete_password() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}
