//! Secrets stored in the OS credential store (Windows Credential Manager,
//! macOS Keychain, Linux Secret Service) — never in the database or logs.
//!
//! Commands and scripts receive each secret as an environment variable
//! `SECRET_<NAME>`; values are redacted from captured output.

use anyhow::{anyhow, Result};

use crate::db::Db;

const SERVICE: &str = "SmartScheduler";
const NAMES_KEY: &str = "secret_names";

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).map_err(|e| anyhow!("Credential store unavailable: {e}"))
}

pub fn list(db: &Db) -> Vec<String> {
    db.get_value(NAMES_KEY).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn set(db: &Db, name: &str, value: &str) -> Result<()> {
    if !valid_name(name) {
        return Err(anyhow!("Secret names may contain A-Z, 0-9 and _ only"));
    }
    entry(name)?.set_password(value).map_err(|e| anyhow!("Could not save secret: {e}"))?;
    let mut names = list(db);
    if !names.iter().any(|n| n == name) {
        names.push(name.to_string());
        names.sort();
        db.set_value(NAMES_KEY, &serde_json::to_string(&names)?)?;
    }
    Ok(())
}

pub fn delete(db: &Db, name: &str) -> Result<()> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(anyhow!("Could not delete secret: {e}")),
    }
    let mut names = list(db);
    names.retain(|n| n != name);
    db.set_value(NAMES_KEY, &serde_json::to_string(&names)?)?;
    Ok(())
}

/// All secrets by name (for `{{secret:NAME}}` in web requests).
pub fn all(db: &Db) -> std::collections::HashMap<String, String> {
    list(db)
        .into_iter()
        .filter_map(|n| {
            let v = entry(&n).ok()?.get_password().ok()?;
            Some((n, v))
        })
        .collect()
}

/// Environment variables for child processes: (`SECRET_NAME`, value).
pub fn env_vars(db: &Db) -> Vec<(String, String)> {
    list(db)
        .into_iter()
        .filter_map(|n| {
            let v = entry(&n).ok()?.get_password().ok()?;
            Some((format!("SECRET_{n}"), v))
        })
        .collect()
}
