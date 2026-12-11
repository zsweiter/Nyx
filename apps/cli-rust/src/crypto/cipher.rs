use base64::{engine::general_purpose::URL_SAFE, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce
};
use ed25519_dalek::{SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use pbkdf2::pbkdf2_hmac;
use std::collections::HashMap;
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Error, Debug)]
pub enum CipherError {
    #[error("Cipher not initialized")]
    NotInitialized,

    #[error("Encryption failed: {0}")]
    EncryptionFailed(String),

    #[error("Decryption failed: {0}")]
    DecryptionFailed(String),

    #[error("Peer not found: {0}")]
    PeerNotFound(String),

    #[error("Invalid key format")]
    InvalidKeyFormat,

    #[error("Storage error: {0}")]
    StorageError(String),

    #[error("Wrong password")]
    WrongPassword,
}

pub trait Store: Send + Sync {
    fn setup(&mut self) -> Result<(), CipherError>;
    fn put(&mut self, id: &str, data: Vec<u8>) -> Result<(), CipherError>;
    fn get(&self, id: &str) -> Result<Option<Vec<u8>>, CipherError>;
    fn delete(&mut self, id: &str) -> Result<(), CipherError>;
    fn has(&self, id: &str) -> Result<bool, CipherError>;
}

pub struct MemoryStore {
    data: HashMap<String, Vec<u8>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
        }
    }
}

impl Store for MemoryStore {
    fn setup(&mut self) -> Result<(), CipherError> {
        Ok(())
    }

    fn put(&mut self, id: &str, data: Vec<u8>) -> Result<(), CipherError> {
        self.data.insert(id.to_string(), data);
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<Vec<u8>>, CipherError> {
        Ok(self.data.get(id).cloned())
    }

    fn delete(&mut self, id: &str) -> Result<(), CipherError> {
        self.data.remove(id);
        Ok(())
    }

    fn has(&self, id: &str) -> Result<bool, CipherError> {
        Ok(self.data.contains_key(id))
    }
}

#[derive(Zeroize, ZeroizeOnDrop)]
struct WrappingKey([u8; 32]);

#[derive(Zeroize, ZeroizeOnDrop)]
struct SharedKey([u8; 32]);

impl SharedKey {
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredIdentity {
    public_key: Vec<u8>,
    encrypted_private_key: Vec<u8>,
    nonce: [u8; 12],
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSharedKey {
    encrypted_key: Vec<u8>,
    nonce: [u8; 12],
}

pub struct Cipher<S: Store> {
    store: S,
    wrapping_key: Option<WrappingKey>,
    identity_private: Option<SigningKey>,
    identity_public: Option<VerifyingKey>,
    peer_keys: HashMap<String, SharedKey>,
    initialized: bool,
}

fn random_bytes(len: usize) -> Vec<u8> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    
    let mut bytes = vec![0u8; len];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let mut val = (now >> (i % 8)) ^ (i as u64 * 0x5DEECE66D) ;
        for _ in 0..3 {
            val = val.wrapping_mul(0x5DEECE66D).wrapping_add(13);
        }
        *byte = val as u8;
    }
    bytes
}

impl<S: Store> Cipher<S> {
    const PBKDF2_ITERATIONS: u32 = 600_000;

    pub fn new(store: S) -> Self {
        Self {
            store,
            wrapping_key: None,
            identity_private: None,
            identity_public: None,
            peer_keys: HashMap::new(),
            initialized: false,
        }
    }

    pub fn init(&mut self, password: Option<&str>) -> Result<(), CipherError> {
        if self.initialized {
            return Ok(());
        }

        self.store.setup()?;

        if let Some(pwd) = password {
            self.init_with_password(pwd)?;
        } else {
            self.init_basic()?;
        }

        self.load_or_create_identity()?;
        self.initialized = true;

        Ok(())
    }

    fn init_basic(&mut self) -> Result<(), CipherError> {
        if let Some(data) = self.store.get("wrapping-key")? {
            if data.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&data);
                self.wrapping_key = Some(WrappingKey(key));
            } else {
                return Err(CipherError::InvalidKeyFormat);
            }
        } else {
            let key = random_bytes(32);
            let mut key_arr = [0u8; 32];
            key_arr.copy_from_slice(&key);
            self.wrapping_key = Some(WrappingKey(key_arr));
            self.store.put("wrapping-key", key)?;
        }

        Ok(())
    }

    fn init_with_password(&mut self, password: &str) -> Result<(), CipherError> {
        let salt = if let Some(data) = self.store.get("salt")? {
            data
        } else {
            let salt = random_bytes(32);
            self.store.put("salt", salt.clone())?;
            salt
        };

        let mut key = [0u8; 32];
        pbkdf2_hmac::<Sha256>(
            password.as_bytes(),
            &salt,
            Self::PBKDF2_ITERATIONS,
            &mut key,
        );

        self.wrapping_key = Some(WrappingKey(key));
        Ok(())
    }

    fn load_or_create_identity(&mut self) -> Result<(), CipherError> {
        if let Some(data) = self.store.get("identity")? {
            let stored: StoredIdentity = serde_json::from_slice(&data)
                .map_err(|e| CipherError::StorageError(e.to_string()))?;

            let wrapping_key = self
                .wrapping_key
                .as_ref()
                .ok_or(CipherError::NotInitialized)?;

            let raw_wrapping_key = &wrapping_key.0;
            let cipher = ChaCha20Poly1305::new_from_slice(raw_wrapping_key)
                .map_err(|_| CipherError::InvalidKeyFormat)?;
            let nonce = Nonce::from_slice(&stored.nonce);

            let decrypted = cipher
                .decrypt(nonce, stored.encrypted_private_key.as_ref())
                .map_err(|_| CipherError::WrongPassword)?;

            let mut key_bytes = [0u8; 32];
            if decrypted.len() != 32 {
                return Err(CipherError::InvalidKeyFormat);
            }
            key_bytes.copy_from_slice(&decrypted);
            
            self.identity_private = Some(SigningKey::from_bytes(&key_bytes));

            let mut pub_bytes = [0u8; 32];
            if stored.public_key.len() != 32 {
                return Err(CipherError::InvalidKeyFormat);
            }
            pub_bytes.copy_from_slice(&stored.public_key);
            
            self.identity_public = Some(
                VerifyingKey::from_bytes(&pub_bytes)
                    .map_err(|_| CipherError::InvalidKeyFormat)?,
            );
        } else {
            let mut seed = [0u8; 32];
            seed.copy_from_slice(&random_bytes(32));
            let identity_private = SigningKey::from_bytes(&seed);
            let identity_public = identity_private.verifying_key();

            let wrapping_key = self
                .wrapping_key
                .as_ref()
                .ok_or(CipherError::NotInitialized)?;

            let mut nonce_bytes = [0u8; 12];
            nonce_bytes.copy_from_slice(&random_bytes(12));
            let nonce = Nonce::from_slice(&nonce_bytes);
            let cipher = ChaCha20Poly1305::new_from_slice(&wrapping_key.0)
                .map_err(|_| CipherError::InvalidKeyFormat)?;

            let private_bytes = identity_private.to_bytes();
            let encrypted = cipher
                .encrypt(nonce, private_bytes.as_ref())
                .map_err(|e| CipherError::EncryptionFailed(e.to_string()))?;

            let stored = StoredIdentity {
                public_key: identity_public.to_bytes().to_vec(),
                encrypted_private_key: encrypted,
                nonce: nonce_bytes,
            };

            let serialized = serde_json::to_vec(&stored)
                .map_err(|e| CipherError::StorageError(e.to_string()))?;

            self.store.put("identity", serialized)?;
            self.identity_private = Some(identity_private);
            self.identity_public = Some(identity_public);
        }

        Ok(())
    }

    pub fn export_public_key(&self) -> Result<String, CipherError> {
        let public = self
            .identity_public
            .as_ref()
            .ok_or(CipherError::NotInitialized)?;

        let bytes = public.to_bytes();
        Ok(URL_SAFE.encode(&bytes))
    }

    pub fn export_fingerprint(&self) -> Result<String, CipherError> {
        let public = self
            .identity_public
            .as_ref()
            .ok_or(CipherError::NotInitialized)?;

        let bytes = public.to_bytes();
        let hash = Sha256::digest(&bytes);

        let mut fingerprint = String::new();
        for (i, byte) in hash[..16].iter().enumerate() {
            if i > 0 && i % 4 == 0 {
                fingerprint.push(' ');
            }
            fingerprint.push_str(&format!("{:02X}", byte));
        }

        Ok(fingerprint)
    }

    pub fn register_peer(
        &mut self,
        peer_id: &str,
        _public_key_b64: &str,
    ) -> Result<(), CipherError> {
        if self.store.has(peer_id)? {
            return Ok(());
        }

        let shared_key = random_bytes(32);
        let mut shared_key_arr = [0u8; 32];
        shared_key_arr.copy_from_slice(&shared_key);

        self.peer_keys
            .insert(peer_id.to_string(), SharedKey(shared_key_arr));

        let wrapping_key = self
            .wrapping_key
            .as_ref()
            .ok_or(CipherError::NotInitialized)?;

        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&random_bytes(12));
        let nonce = Nonce::from_slice(&nonce_bytes);

        let cipher = ChaCha20Poly1305::new_from_slice(&wrapping_key.0)
            .map_err(|_| CipherError::InvalidKeyFormat)?;
        let encrypted = cipher
            .encrypt(nonce, shared_key_arr.as_slice())
            .map_err(|e| CipherError::EncryptionFailed(e.to_string()))?;

        let stored = StoredSharedKey {
            encrypted_key: encrypted,
            nonce: nonce_bytes,
        };

        let serialized =
            serde_json::to_vec(&stored).map_err(|e| CipherError::StorageError(e.to_string()))?;

        self.store.put(peer_id, serialized)?;

        Ok(())
    }

    pub fn remove_peer(&mut self, peer_id: &str) -> Result<(), CipherError> {
        self.peer_keys.remove(peer_id);
        self.store.delete(peer_id)?;
        Ok(())
    }

    pub fn has_peer(&self, peer_id: &str) -> Result<bool, CipherError> {
        self.store.has(peer_id)
    }

    fn get_peer_key(&mut self, peer_id: &str) -> Result<&SharedKey, CipherError> {
        if !self.peer_keys.contains_key(peer_id) {
            let data = self
                .store
                .get(peer_id)?
                .ok_or_else(|| CipherError::PeerNotFound(peer_id.to_string()))?;

            let stored: StoredSharedKey = serde_json::from_slice(&data)
                .map_err(|e| CipherError::StorageError(e.to_string()))?;

            let wrapping_key = self
                .wrapping_key
                .as_ref()
                .ok_or(CipherError::NotInitialized)?;

            let raw_wrapping_key = &wrapping_key.0;
            let cipher = ChaCha20Poly1305::new_from_slice(raw_wrapping_key)
                .map_err(|_| CipherError::InvalidKeyFormat)?;
            let nonce = Nonce::from_slice(&stored.nonce);

            let decrypted = cipher
                .decrypt(nonce, stored.encrypted_key.as_ref())
                .map_err(|e| CipherError::DecryptionFailed(e.to_string()))?;

            let mut shared_key = [0u8; 32];
            shared_key.copy_from_slice(&decrypted);

            self.peer_keys
                .insert(peer_id.to_string(), SharedKey(shared_key));
        }

        Ok(self.peer_keys.get(peer_id).unwrap())
    }

    pub fn encrypt_text(&mut self, plaintext: &str, peer_id: &str) -> Result<String, CipherError> {
        let peer_key = self.get_peer_key(peer_id)?;

        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&random_bytes(12));
        let nonce = Nonce::from_slice(&nonce_bytes);

        let cipher = ChaCha20Poly1305::new_from_slice(&peer_key.0)
            .map_err(|_| CipherError::InvalidKeyFormat)?;
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| CipherError::EncryptionFailed(e.to_string()))?;

        let mut packed = Vec::with_capacity(12 + ciphertext.len());
        packed.extend_from_slice(&nonce_bytes);
        packed.extend_from_slice(&ciphertext);

        Ok(URL_SAFE.encode(&packed))
    }

    pub fn decrypt_text(
        &mut self,
        encrypted_b64: &str,
        peer_id: &str,
    ) -> Result<String, CipherError> {
        let peer_key = self.get_peer_key(peer_id)?;

        let packed = URL_SAFE
            .decode(encrypted_b64)
            .map_err(|_| CipherError::DecryptionFailed("Invalid base64".into()))?;

        if packed.len() < 12 {
            return Err(CipherError::DecryptionFailed("Message too short".into()));
        }

        let nonce = Nonce::from_slice(&packed[..12]);
        let ciphertext = &packed[12..];

        let cipher = ChaCha20Poly1305::new_from_slice(&peer_key.0)
            .map_err(|_| CipherError::InvalidKeyFormat)?;
        let plaintext = cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| CipherError::DecryptionFailed(e.to_string()))?;

        String::from_utf8(plaintext)
            .map_err(|_| CipherError::DecryptionFailed("Invalid UTF-8".into()))
    }

    pub fn encrypt_bytes(&mut self, data: &[u8], peer_id: &str) -> Result<Vec<u8>, CipherError> {
        let peer_key = self.get_peer_key(peer_id)?;

        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&random_bytes(12));
        let nonce = Nonce::from_slice(&nonce_bytes);

        let cipher = ChaCha20Poly1305::new_from_slice(&peer_key.0)
            .map_err(|_| CipherError::InvalidKeyFormat)?;
        let ciphertext = cipher
            .encrypt(nonce, data)
            .map_err(|e| CipherError::EncryptionFailed(e.to_string()))?;

        let mut packed = Vec::with_capacity(12 + ciphertext.len());
        packed.extend_from_slice(&nonce_bytes);
        packed.extend_from_slice(&ciphertext);

        Ok(packed)
    }

    pub fn decrypt_bytes(
        &mut self,
        encrypted: &[u8],
        peer_id: &str,
    ) -> Result<Vec<u8>, CipherError> {
        let peer_key = self.get_peer_key(peer_id)?;

        let mut nonce_bytes: [u8; 12] = [0u8; 12];
        if encrypted.len() < 12 {
            return Err(CipherError::DecryptionFailed("Message too short".into()));
        }

        nonce_bytes.copy_from_slice(&encrypted[..12]);

        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = &encrypted[12..];

        let cipher = ChaCha20Poly1305::new_from_slice(&peer_key.0)
            .map_err(|_| CipherError::InvalidKeyFormat)?;
        cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| CipherError::DecryptionFailed(e.to_string()))
    }

    pub fn is_ready(&self) -> bool {
        self.initialized
    }

    pub fn clear_cache(&mut self) {
        self.peer_keys.clear();
    }
}