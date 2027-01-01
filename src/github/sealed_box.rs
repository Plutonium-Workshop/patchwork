//! GitHub Actions secrets are encrypted with a libsodium "sealed box"
//! (ephemeral X25519 key + XSalsa20-Poly1305, nonce = BLAKE2b-192(epk || rpk)).
//! This module implements that format with pure-Rust primitives.

use base64::Engine;
use blake2::digest::{Update, VariableOutput};
use blake2::Blake2bVar;
use crypto_box::aead::rand_core::OsRng;
use crypto_box::aead::Aead;
use crypto_box::{PublicKey, SalsaBox, SecretKey};

/// Seals `plaintext` for the base64-encoded X25519 public key and returns base64 ciphertext.
pub fn seal(public_key_b64: &str, plaintext: &[u8]) -> Result<String, String> {
    let key_bytes = base64::engine::general_purpose::STANDARD
        .decode(public_key_b64.trim())
        .map_err(|e| format!("Invalid repository public key: {e}"))?;
    if key_bytes.len() != 32 {
        return Err("Invalid repository public key length.".into());
    }
    let mut key_arr = [0u8; 32];
    key_arr.copy_from_slice(&key_bytes);
    let recipient = PublicKey::from(key_arr);
    let ephemeral_secret = SecretKey::generate(&mut OsRng);
    let ephemeral_public = ephemeral_secret.public_key();
    let epk = ephemeral_public.to_bytes();
    let rpk = recipient.to_bytes();

    let mut hasher = Blake2bVar::new(24).map_err(|e| format!("Hash init failed: {e}"))?;
    hasher.update(&epk);
    hasher.update(&rpk);
    let mut nonce_bytes = [0u8; 24];
    hasher
        .finalize_variable(&mut nonce_bytes)
        .map_err(|e| format!("Hash failed: {e}"))?;
    let nonce = crypto_box::Nonce::from_slice(&nonce_bytes);

    let cipher = SalsaBox::new(&recipient, &ephemeral_secret);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| "Could not encrypt secret.".to_string())?;
    let mut sealed = Vec::with_capacity(32 + ciphertext.len());
    sealed.extend_from_slice(&epk);
    sealed.extend_from_slice(&ciphertext);
    Ok(base64::engine::general_purpose::STANDARD.encode(sealed))
}

/// Opens a sealed box (used by tests to prove the format is self-consistent).
pub fn open(secret: &SecretKey, sealed_b64: &str) -> Result<Vec<u8>, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(sealed_b64.trim())
        .map_err(|e| e.to_string())?;
    if raw.len() < 32 + 16 {
        return Err("sealed box too short".into());
    }
    let mut epk_arr = [0u8; 32];
    epk_arr.copy_from_slice(&raw[..32]);
    let epk = PublicKey::from(epk_arr);
    let rpk = secret.public_key().to_bytes();
    let mut hasher = Blake2bVar::new(24).map_err(|e| e.to_string())?;
    hasher.update(&epk_arr);
    hasher.update(&rpk);
    let mut nonce_bytes = [0u8; 24];
    hasher.finalize_variable(&mut nonce_bytes).map_err(|e| e.to_string())?;
    let nonce = crypto_box::Nonce::from_slice(&nonce_bytes);
    let cipher = SalsaBox::new(&epk, secret);
    cipher.decrypt(nonce, &raw[32..]).map_err(|_| "decryption failed".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_box_roundtrip() {
        let recipient_secret = SecretKey::generate(&mut OsRng);
        let pk_b64 = base64::engine::general_purpose::STANDARD.encode(recipient_secret.public_key().to_bytes());
        let sealed = seal(&pk_b64, b"super-secret-token").unwrap();
        let opened = open(&recipient_secret, &sealed).unwrap();
        assert_eq!(opened, b"super-secret-token");
        // Sealing twice must produce different ciphertexts (ephemeral keys and nonces differ).
        let sealed2 = seal(&pk_b64, b"super-secret-token").unwrap();
        assert_ne!(sealed, sealed2);
    }

    #[test]
    fn sealed_box_rejects_bad_key() {
        assert!(seal("not-base64!!", b"x").is_err());
        assert!(seal("aGVsbG8=", b"x").is_err());
    }
}
