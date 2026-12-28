use keyring::Entry;

const SERVICE: &str = "rustchart-oanda";
const DEFAULT_ENTRY: &str = "__default__";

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
        for key in [account_id, DEFAULT_ENTRY] {
            let entry = Entry::new(SERVICE, key).map_err(|e| e.to_string())?;
            match entry.delete_password() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    }
}
