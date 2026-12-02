//! Credential storage for the ChatGPT plan provider.
//!
//! Production uses the OS credential vault (macOS Keychain / Windows Credential
//! Manager) through the `keyring` crate. Tokens never touch SQLite, logs, the
//! renderer or backups. Tests use an in-memory store.

use crate::error::{AppError, AppResult};
use crate::providers::chatgpt::oauth::TokenSet;
use std::sync::Mutex;

pub const KEYRING_SERVICE: &str = "com.studyspace.desktop";
pub const KEYRING_ACCOUNT: &str = "chatgpt-plan";

pub trait TokenStore: Send + Sync {
    fn load(&self) -> AppResult<Option<TokenSet>>;
    /// Replace the whole token set atomically (access + rotated refresh token + expiry + scopes).
    fn save(&self, tokens: &TokenSet) -> AppResult<()>;
    fn delete(&self) -> AppResult<()>;
}

pub struct KeyringStore {
    service: String,
    account: String,
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self { service: KEYRING_SERVICE.into(), account: KEYRING_ACCOUNT.into() }
    }
}

impl KeyringStore {
    fn entry(&self) -> AppResult<keyring::Entry> {
        keyring::Entry::new(&self.service, &self.account).map_err(|e| AppError::storage(format!("Credential store unavailable: {e}")).retryable(false))
    }
}

impl TokenStore for KeyringStore {
    fn load(&self) -> AppResult<Option<TokenSet>> {
        match self.entry()?.get_password() {
            Ok(json) => serde_json::from_str(&json).map(Some).map_err(|_| AppError::storage("Stored sign-in data is unreadable. Reconnect ChatGPT.")),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::storage(format!("Could not read from the credential store: {e}"))),
        }
    }

    fn save(&self, tokens: &TokenSet) -> AppResult<()> {
        let json = serde_json::to_string(tokens)?;
        self.entry()?.set_password(&json).map_err(|e| AppError::storage(format!("Could not save to the credential store: {e}")))
    }

    fn delete(&self) -> AppResult<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::storage(format!("Could not remove the stored sign-in: {e}"))),
        }
    }
}

#[derive(Default)]
pub struct MemoryStore(Mutex<Option<TokenSet>>);

impl TokenStore for MemoryStore {
    fn load(&self) -> AppResult<Option<TokenSet>> {
        Ok(self.0.lock().unwrap_or_else(|p| p.into_inner()).clone())
    }
    fn save(&self, tokens: &TokenSet) -> AppResult<()> {
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(tokens.clone());
        Ok(())
    }
    fn delete(&self) -> AppResult<()> {
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }
}
