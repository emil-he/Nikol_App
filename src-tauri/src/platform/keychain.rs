//! OS credential vault access (macOS Keychain, Windows Credential Manager) behind
//! a small trait so services can be tested with an in-memory store. Values are
//! opaque strings (callers store JSON). Never log values.
//!
//! Windows Credential Manager limits a credential blob to 2,560 bytes (UTF-16),
//! which an OAuth token set (JWT access token + refresh token + ID token) exceeds.
//! [`KeyringStore`] therefore transparently splits long values into chunks
//! (found by the live sign-in check on 2026-12-02). Chunks are written under a
//! fresh generation id before the header entry is switched to it, so a crash
//! mid-save leaves the previous value intact.

use crate::error::{AppError, AppResult};
use std::collections::HashMap;
use std::sync::Mutex;

pub const SERVICE: &str = "com.studyspace.desktop";

/// Max characters per vault entry. Windows: 2,560-byte UTF-16 limit → stay well under
/// 1,280 chars. Other platforms have far larger limits; keep a single entry there.
#[cfg(target_os = "windows")]
pub const MAX_ENTRY_CHARS: usize = 1_000;
#[cfg(not(target_os = "windows"))]
pub const MAX_ENTRY_CHARS: usize = 32_000;

const CHUNK_PREFIX: &str = "studyspace-chunked:v1:";

pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> AppResult<Option<String>>;
    fn set(&self, account: &str, value: &str) -> AppResult<()>;
    fn delete(&self, account: &str) -> AppResult<()>;
}

/// Raw single-entry access to the OS vault via the `keyring` crate.
#[derive(Default)]
pub struct RawKeyring;

impl SecretStore for RawKeyring {
    fn get(&self, account: &str) -> AppResult<Option<String>> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(vault_err)?;
        match entry.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(vault_err(e)),
        }
    }
    fn set(&self, account: &str, value: &str) -> AppResult<()> {
        keyring::Entry::new(SERVICE, account).and_then(|e| e.set_password(value)).map_err(vault_err)
    }
    fn delete(&self, account: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(vault_err)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(vault_err(e)),
        }
    }
}

fn vault_err(e: keyring::Error) -> AppError {
    // The error text never contains the secret itself.
    AppError::storage(format!("The system keychain could not be used: {e}"))
}

/// Splits values longer than `max_chars` across several vault entries.
pub struct ChunkedStore<S: SecretStore> {
    raw: S,
    max_chars: usize,
}

impl<S: SecretStore> ChunkedStore<S> {
    pub fn new(raw: S, max_chars: usize) -> Self {
        assert!(max_chars >= 64, "chunk size too small");
        Self { raw, max_chars }
    }

    fn part_account(account: &str, generation: &str, i: usize) -> String {
        format!("{account}.part{generation}.{i}")
    }

    /// Parse a header value into (generation, part count).
    fn parse_header(v: &str) -> Option<(String, usize)> {
        let rest = v.strip_prefix(CHUNK_PREFIX)?;
        let (generation, n) = rest.split_once(':')?;
        let n: usize = n.parse().ok()?;
        if generation.is_empty() || !generation.chars().all(|c| c.is_ascii_alphanumeric()) || n == 0 || n > 64 {
            return None;
        }
        Some((generation.to_string(), n))
    }

    fn delete_parts(&self, account: &str, header: Option<&str>) {
        if let Some((generation, n)) = header.and_then(Self::parse_header) {
            for i in 0..n {
                let _ = self.raw.delete(&Self::part_account(account, &generation, i));
            }
        }
    }
}

impl<S: SecretStore> SecretStore for ChunkedStore<S> {
    fn get(&self, account: &str) -> AppResult<Option<String>> {
        let Some(v) = self.raw.get(account)? else { return Ok(None) };
        let Some((generation, n)) = Self::parse_header(&v) else { return Ok(Some(v)) };
        let mut out = String::new();
        for i in 0..n {
            match self.raw.get(&Self::part_account(account, &generation, i))? {
                Some(part) => out.push_str(&part),
                None => return Err(AppError::storage("Stored credentials are incomplete. Reconnect to continue.").retryable(false)),
            }
        }
        Ok(Some(out))
    }

    fn set(&self, account: &str, value: &str) -> AppResult<()> {
        let previous = self.raw.get(account)?;
        let char_len = value.chars().count();
        if char_len <= self.max_chars && !value.starts_with(CHUNK_PREFIX) {
            self.raw.set(account, value)?;
        } else {
            let generation = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            let chars: Vec<char> = value.chars().collect();
            let parts: Vec<String> = chars.chunks(self.max_chars).map(|c| c.iter().collect()).collect();
            for (i, part) in parts.iter().enumerate() {
                self.raw.set(&Self::part_account(account, &generation, i), part)?;
            }
            // Switch the header last: until here the previous value stays readable.
            self.raw.set(account, &format!("{CHUNK_PREFIX}{generation}:{}", parts.len()))?;
        }
        // Remove the previous generation's parts (best effort; they are unreachable now).
        self.delete_parts(account, previous.as_deref());
        Ok(())
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        let current = self.raw.get(account)?;
        self.delete_parts(account, current.as_deref());
        self.raw.delete(account)
    }
}

/// The real OS vault with transparent chunking for long values.
pub struct KeyringStore(ChunkedStore<RawKeyring>);

impl Default for KeyringStore {
    fn default() -> Self {
        Self(ChunkedStore::new(RawKeyring, MAX_ENTRY_CHARS))
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, account: &str) -> AppResult<Option<String>> {
        self.0.get(account)
    }
    fn set(&self, account: &str, value: &str) -> AppResult<()> {
        self.0.set(account, value)
    }
    fn delete(&self, account: &str) -> AppResult<()> {
        self.0.delete(account)
    }
}

/// In-memory store for tests and development fixtures.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl MemoryStore {
    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> AppResult<Option<String>> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }
    fn set(&self, account: &str, value: &str) -> AppResult<()> {
        self.0.lock().unwrap().insert(account.to_string(), value.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) -> AppResult<()> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A raw store that, like Windows Credential Manager, rejects values over a limit.
    #[derive(Default)]
    struct LimitedStore(MemoryStore);
    impl SecretStore for LimitedStore {
        fn get(&self, a: &str) -> AppResult<Option<String>> {
            self.0.get(a)
        }
        fn set(&self, a: &str, v: &str) -> AppResult<()> {
            if v.encode_utf16().count() * 2 > 2560 {
                return Err(AppError::storage("longer than platform limit"));
            }
            self.0.set(a, v)
        }
        fn delete(&self, a: &str) -> AppResult<()> {
            self.0.delete(a)
        }
    }

    fn token_like(n: usize) -> String {
        (0..n).map(|i| char::from(b'a' + (i % 26) as u8)).collect()
    }

    #[test]
    fn oversized_token_set_round_trips_under_windows_limit() {
        let store = ChunkedStore::new(LimitedStore::default(), 1_000);
        let big = token_like(4_321);
        // The raw limited store alone would reject it (the bug found live).
        assert!(LimitedStore::default().set("x", &big).is_err());
        store.set("chatgpt-plan", &big).unwrap();
        assert_eq!(store.get("chatgpt-plan").unwrap().as_deref(), Some(big.as_str()));
    }

    #[test]
    fn rewriting_removes_previous_generation_and_small_values_stay_single() {
        let store = ChunkedStore::new(MemoryStore::default(), 100);
        store.set("acc", &token_like(450)).unwrap();
        assert_eq!(store.raw.len(), 1 + 5);
        store.set("acc", &token_like(320)).unwrap();
        assert_eq!(store.raw.len(), 1 + 4, "old parts must be cleaned up");
        store.set("acc", "short").unwrap();
        assert_eq!(store.raw.len(), 1);
        assert_eq!(store.get("acc").unwrap().as_deref(), Some("short"));
        store.delete("acc").unwrap();
        assert!(store.raw.is_empty());
        assert!(store.get("acc").unwrap().is_none());
    }

    #[test]
    fn missing_part_is_an_error_not_a_truncated_secret() {
        let store = ChunkedStore::new(MemoryStore::default(), 100);
        store.set("acc", &token_like(250)).unwrap();
        let header = store.raw.get("acc").unwrap().unwrap();
        let (generation, _) = ChunkedStore::<MemoryStore>::parse_header(&header).unwrap();
        store.raw.delete(&format!("acc.part{generation}.1")).unwrap();
        assert!(store.get("acc").is_err());
    }

    #[test]
    fn values_that_look_like_headers_are_stored_safely() {
        let store = ChunkedStore::new(MemoryStore::default(), 100);
        let tricky = format!("{CHUNK_PREFIX}abc:3");
        store.set("acc", &tricky).unwrap();
        assert_eq!(store.get("acc").unwrap().as_deref(), Some(tricky.as_str()));
    }

    #[test]
    fn crash_before_header_switch_keeps_previous_value() {
        let store = ChunkedStore::new(MemoryStore::default(), 100);
        store.set("acc", "old-value").unwrap();
        // Simulate a crash after writing new parts but before the header switch.
        store.raw.set("acc.partdeadbeef0000.0", &token_like(100)).unwrap();
        assert_eq!(store.get("acc").unwrap().as_deref(), Some("old-value"));
    }
}
