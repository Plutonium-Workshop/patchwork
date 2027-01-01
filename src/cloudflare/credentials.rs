//! Windows Credential Manager storage for Cloudflare API tokens.
//!
//! The database stores only credential metadata and `token_ref`; token values live in the
//! Windows secure credential store through the `keyring` crate. Tokens are never printed,
//! logged, stored in repository files, or included in error messages.

pub const KEYRING_SERVICE: &str = "Patchwork.Cloudflare";

fn entry(token_ref: &str) -> Result<keyring::Entry, String> {
    if token_ref.trim().is_empty() {
        return Err("Missing credential reference.".into());
    }
    keyring::Entry::new(KEYRING_SERVICE, token_ref)
        .map_err(|e| format!("Windows Credential Manager is unavailable: {e}"))
}

/// Creates a unique reference used to associate credential metadata with a stored token.
pub fn new_token_ref() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("cloudflare-{nanos:x}-{:x}-{seq:x}", std::process::id())
}

/// Stores a Cloudflare API token under `token_ref`.
pub fn store_token(token_ref: &str, token: &str) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("Enter a Cloudflare API token.".into());
    }
    entry(token_ref)?
        .set_password(token)
        .map_err(|e| format!("Could not save the Cloudflare token in Windows Credential Manager: {e}"))
}

/// Loads a stored Cloudflare API token. Returns `Ok(None)` when the credential is missing.
pub fn load_token(token_ref: &str) -> Result<Option<String>, String> {
    match entry(token_ref)?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Could not read the Cloudflare token from Windows Credential Manager: {e}")),
    }
}

/// Removes a stored Cloudflare API token. Missing entries are treated as already removed.
pub fn delete_token(token_ref: &str) -> Result<(), String> {
    match entry(token_ref)?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Could not remove the Cloudflare token from Windows Credential Manager: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_refs_are_unique_and_scoped() {
        let a = new_token_ref();
        let b = new_token_ref();
        assert_ne!(a, b);
        assert!(a.starts_with("cloudflare-"));
        assert!(b.starts_with("cloudflare-"));
    }

    #[test]
    fn empty_tokens_and_refs_are_rejected() {
        assert!(store_token("ref", "   ").unwrap_err().contains("Enter a Cloudflare API token"));
        assert!(store_token("", "token-value").unwrap_err().contains("credential reference"));
    }
}
