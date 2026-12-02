//! Credential storage for the ChatGPT plan provider.
//!
//! Production uses the OS credential vault (macOS Keychain / Windows Credential
//! Manager) through [`crate::platform::keychain::KeyringStore`], which chunks long
//! values so the token set fits Windows' 2,560-byte credential limit. Tokens never
//! touch SQLite, logs, the renderer or backups. Tests use an in-memory store.

use crate::error::{AppError, AppResult};
use crate::platform::keychain::{self, SecretStore};
use crate::providers::chatgpt::oauth::TokenSet;
use std::sync::Mutex;

pub const KEYRING_SERVICE: &str = keychain::SERVICE;
pub const KEYRING_ACCOUNT: &str = "chatgpt-plan";

pub trait TokenStore: Send + Sync {
    fn load(&self) -> AppResult<Option<TokenSet>>;
    /// Replace the whole token set atomically (access + rotated refresh token + expiry + scopes).
    fn save(&self, tokens: &TokenSet) -> AppResult<()>;
    fn delete(&self) -> AppResult<()>;
}

/// OS-vault token store (chunked; see module docs).
pub struct KeyringStore {
    vault: Box<dyn SecretStore>,
    account: String,
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self { vault: Box::new(keychain::KeyringStore::default()), account: KEYRING_ACCOUNT.into() }
    }
}

impl KeyringStore {
    /// Token store over any vault (used by tests to simulate platform limits).
    pub fn with_vault(vault: Box<dyn SecretStore>) -> Self {
        Self { vault, account: KEYRING_ACCOUNT.into() }
    }
}

impl TokenStore for KeyringStore {
    fn load(&self) -> AppResult<Option<TokenSet>> {
        match self.vault.get(&self.account) {
            Ok(Some(json)) => serde_json::from_str(&json).map(Some).map_err(|_| AppError::storage("Stored sign-in data is unreadable. Reconnect ChatGPT.")),
            Ok(None) => Ok(None),
            Err(e) => Err(AppError::storage(format!("Could not read from the credential store: {}", e.message))),
        }
    }

    fn save(&self, tokens: &TokenSet) -> AppResult<()> {
        let json = serde_json::to_string(tokens)?;
        self.vault
            .set(&self.account, &json)
            .map_err(|e| AppError::storage(format!("Could not save to the credential store: {}", e.message)))
    }

    fn delete(&self) -> AppResult<()> {
        self.vault
            .delete(&self.account)
            .map_err(|e| AppError::storage(format!("Could not remove the stored sign-in: {}", e.message)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::keychain::{ChunkedStore, MemoryStore as VaultMemory};

    /// Regression for the live failure on 2026-12-02: a real-sized token set
    /// (JWT access + refresh + ID token) must save and load through a vault that
    /// enforces Windows' 2,560-byte limit per entry.
    #[test]
    fn real_sized_token_set_saves_under_windows_entry_limit() {
        struct Limited(VaultMemory);
        impl SecretStore for Limited {
            fn get(&self, a: &str) -> AppResult<Option<String>> {
                self.0.get(a)
            }
            fn set(&self, a: &str, v: &str) -> AppResult<()> {
                if v.encode_utf16().count() * 2 > 2560 {
                    return Err(AppError::storage("Attribute 'password encoded as UTF-16' is longer than platform limit of 2560 chars"));
                }
                self.0.set(a, v)
            }
            fn delete(&self, a: &str) -> AppResult<()> {
                self.0.delete(a)
            }
        }
        let jwt = |n: usize| format!("eyJ{}", "x".repeat(n));
        let tokens = TokenSet {
            access_token: jwt(1_900),
            refresh_token: Some(jwt(400)),
            id_token: Some(jwt(1_400)),
            expires_at: 1,
            scope: "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct".into(),
            client_id: "oaiapp_test".into(),
        };
        let store = KeyringStore::with_vault(Box::new(ChunkedStore::new(Limited(VaultMemory::default()), 1_000)));
        store.save(&tokens).unwrap();
        let back = store.load().unwrap().unwrap();
        assert_eq!(back.access_token, tokens.access_token);
        assert_eq!(back.refresh_token, tokens.refresh_token);
        store.delete().unwrap();
        assert!(store.load().unwrap().is_none());
    }
}
