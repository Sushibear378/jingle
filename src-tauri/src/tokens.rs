use anyhow::Result;
use keyring::Entry;

const SERVICE: &str = "jingle";
const REFRESH_TOKEN_KEY: &str = "google_refresh_token";

fn entry() -> Result<Entry> {
    Ok(Entry::new(SERVICE, REFRESH_TOKEN_KEY)?)
}

pub fn save_refresh_token(token: &str) -> Result<()> {
    entry()?.set_password(token)?;
    Ok(())
}

pub fn load_refresh_token() -> Result<Option<String>> {
    match entry()?.get_password() {
        Ok(t) => Ok(Some(t)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn delete_refresh_token() -> Result<()> {
    match entry()?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
