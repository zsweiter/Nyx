use anyhow::{Result, anyhow};
use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, KeyInit},
};
use rand::RngCore;

pub const NONCE_SIZE: usize = 12;
pub const KEY_SIZE: usize = 32;

pub type Key = [u8; KEY_SIZE];
pub type NonceBytes = [u8; NONCE_SIZE];

pub fn nonce() -> NonceBytes {
    let mut n = [0u8; NONCE_SIZE];
    rand::thread_rng().fill_bytes(&mut n);
    n
}

/// Encrypts data using ChaCha20Poly1305.
/// Returns Result to avoid panics during encryption.
pub fn encrypt(plaintext: &[u8], key: &Key, nonce: &NonceBytes) -> Result<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new_from_slice(key).map_err(|e| anyhow!("Encryption failed: {}", e))?;
    let nonce = Nonce::from_slice(nonce);

    cipher.encrypt(nonce, plaintext).map_err(|e| anyhow!("Encryption failed: {}", e))
}

/// Decrypts data using ChaCha20Poly1305.
pub fn decrypt(ciphertext: &[u8], key: &Key, nonce: &NonceBytes) -> Result<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new_from_slice(key).map_err(|e| anyhow!("Decryption failed: {}", e))?;
    let nonce = Nonce::from_slice(nonce);

    cipher.decrypt(nonce, ciphertext).map_err(|e| anyhow!("Decryption failed: {}", e))
}
