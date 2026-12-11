// use anyhow::{Context, Result, anyhow};
// use hkdf::Hkdf;
// use sha2::Sha256;
// use std::collections::HashMap;
// use std::fs;
// use std::path::{Path, PathBuf};
// use std::sync::{Arc, RwLock};
// use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret};

// use crate::keyring::cipher::{self, NonceBytes};

// const KEY_DIR: &str = ".aris/keys";
// const HKDF_SALT: &[u8] = b"sentinel-e2e-encryption-v1";

// /// Thread-safe Key Manager for E2E encryption.
// /// Uses X25519 for Key Exchange and HKDF for symmetric key derivation.
// pub struct KeyStore {
//     #[allow(dead_code)]
//     key_path: PathBuf,
//     // Wrapped in Arc for internal immutability or sharing if expanded
//     x25519_secret: StaticSecret,
//     x25519_public: X25519PublicKey,
//     // Peers are stored in a thread-safe RwLock
//     peers: Arc<RwLock<HashMap<String, X25519PublicKey>>>,
// }

// impl KeyStore {
//     /// Initializes the manager, loading or generating keypairs.
//     pub fn new(namespace: &str, regenerate: bool) -> Result<Self> {
//         let home = dirs::home_dir().ok_or_else(|| anyhow!("Could not find home directory"))?;
//         let key_path = home.join(KEY_DIR).join(namespace);

//         fs::create_dir_all(&key_path).context("Failed to create key directory")?;

//         // Try to load existing keys or generate new ones
//         let (secret, public) = if !regenerate && key_path.join("x25519_secret.key").exists() {
//             Self::load_keys_from_disk(&key_path)?
//         } else {
//             Self::generate_and_save_keys(&key_path)?
//         };

//         Ok(Self {
//             key_path,
//             x25519_secret: secret,
//             x25519_public: public,
//             peers: Arc::new(RwLock::new(HashMap::new())),
//         })
//     }

//     fn load_keys_from_disk(path: &Path) -> Result<(StaticSecret, X25519PublicKey)> {
//         let secret_bytes = fs::read(path.join("x25519_secret.key"))?;
//         let public_bytes = fs::read(path.join("x25519_public.key"))?;

//         if secret_bytes.len() != 32 || public_bytes.len() != 32 {
//             return Err(anyhow!("Invalid key file size on disk"));
//         }

//         let mut secret_arr = [0u8; 32];
//         secret_arr.copy_from_slice(&secret_bytes[..32]);
//         let secret = StaticSecret::from(secret_arr);

//         let mut public_arr = [0u8; 32];
//         public_arr.copy_from_slice(&public_bytes[..32]);
//         let public = X25519PublicKey::from(public_arr);

//         Ok((secret, public))
//     }

//     fn generate_and_save_keys(path: &Path) -> Result<(StaticSecret, X25519PublicKey)> {
//         let secret = StaticSecret::random_from_rng(rand::thread_rng());
//         let public = X25519PublicKey::from(&secret);

//         fs::write(path.join("x25519_secret.key"), secret.as_bytes())?;
//         fs::write(path.join("x25519_public.key"), public.as_bytes())?;

//         Ok((secret, public))
//     }

//     /// Derives a high-entropy symmetric key using HKDF-SHA256.
//     /// This prevents using the raw Diffie-Hellman output directly.
//     fn derive_symmetric_key(&self, peer_id: &str) -> Result<[u8; 32]> {
//         let peer_public = self.get_peer_public_key(peer_id)?;
//         let shared_secret = self.x25519_secret.diffie_hellman(&peer_public);

//         let hk = Hkdf::<Sha256>::new(Some(HKDF_SALT), shared_secret.as_bytes());
//         let mut okm = [0u8; 32];
//         hk.expand(b"session-key", &mut okm).map_err(|_| anyhow!("HKDF expansion failed"))?;

//         Ok(okm)
//     }

//     pub fn derive_shared_key(&self, peer_id: &str) -> Result<[u8; 32]> {
//         self.derive_symmetric_key(peer_id)
//     }

//     /// Encrypt raw message using session_key of peer_id
//     pub fn encrypt_message(&self, peer_id: &str, message: &[u8]) -> Result<Vec<u8>> {
//         let session_key = self.derive_symmetric_key(peer_id)?;
//         let nonce_bytes = cipher::nonce();
//         let ciphertext = cipher::encrypt(message, &session_key, &nonce_bytes)?;

//         Ok([nonce_bytes.to_vec(), ciphertext].concat())
//     }

//     /// Decrypt raw messages messages using peer_id for retrieve session_key
//     pub fn decrypt_message(&self, peer_id: &str, encrypted_data: &[u8]) -> Result<Vec<u8>> {
//         if encrypted_data.len() < 12 {
//             return Err(anyhow!("Ciphertext too short: missing nonce"));
//         }

//         let session_key = self.derive_symmetric_key(peer_id)?;
//         let (nonce_part, ciphertext_part) = encrypted_data.split_at(12);
//         let nonce_bytes: NonceBytes = nonce_part.try_into().map_err(|_| anyhow!("Fail transform nonce bytes"))?;

//         let decrypted = cipher::decrypt(ciphertext_part, &session_key, &nonce_bytes)?;

//         Ok(decrypted)
//     }

//     pub fn add_peer(&self, peer_id: String, public_key: X25519PublicKey) -> Result<()> {
//         let mut peers = self.peers.write().map_err(|_| anyhow!("Poisoned lock in peers map"))?;
//         peers.insert(peer_id, public_key);
//         Ok(())
//     }

//     pub fn get_peer_public_key(&self, peer_id: &str) -> Result<X25519PublicKey> {
//         let peers = self.peers.read().map_err(|_| anyhow!("Poisoned lock in peers map"))?;
//         peers.get(peer_id).cloned().ok_or_else(|| anyhow!("Peer '{}' not found", peer_id))
//     }

//     pub fn get_public_key(&self) -> X25519PublicKey {
//         self.x25519_public
//     }
// }

// use anyhow::{anyhow, Context, Result};
// use dashmap::DashMap;
// use hkdf::Hkdf;
// use sha2::Sha256;
// use std::{
//     fs,
//     path::{Path, PathBuf},
// };

// use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret};
// use zeroize::Zeroizing;

// use crate::keyring::cipher::{self, NonceBytes};

// const KEY_DIR: &str = ".nyx/keys";
// const HKDF_SALT: &[u8] = b"nyx-e2e-v3";
// const SESSION_INFO: &[u8] = b"session-key";

// type SessionKey = [u8; 32];

// pub struct KeyStore {
//     key_path: PathBuf,

//     // 🔐 secure memory-wrapped private key
//     secret: Zeroizing<StaticSecret>,
//     public: X25519PublicKey,

//     // 🚀 lock-free concurrent maps
//     peers: DashMap<String, X25519PublicKey>,
//     sessions: DashMap<String, SessionKey>,
// }

// impl KeyStore {
//     pub fn new(namespace: &str, regenerate: bool) -> Result<Self> {
//         let home = dirs::home_dir()
//             .ok_or_else(|| anyhow!("home dir not found"))?;

//         let key_path = home.join(KEY_DIR).join(namespace);
//         fs::create_dir_all(&key_path).context("failed to create key dir")?;

//         let (secret, public) = if !regenerate && Self::exists(&key_path) {
//             Self::load(&key_path)?
//         } else {
//             Self::generate(&key_path)?
//         };

//         Ok(Self {
//             key_path,
//             secret: Zeroizing::new(secret),
//             public,
//             peers: DashMap::new(),
//             sessions: DashMap::new(),
//         })
//     }

//     fn exists(path: &Path) -> bool {
//         path.join("secret.key").exists()
//     }

//     fn load(path: &Path) -> Result<(StaticSecret, X25519PublicKey)> {
//         let sk = fs::read(path.join("secret.key"))?;
//         let pk = fs::read(path.join("public.key"))?;

//         if sk.len() != 32 || pk.len() != 32 {
//             return Err(anyhow!("invalid key size"));
//         }

//         let mut sk_arr = [0u8; 32];
//         sk_arr.copy_from_slice(&sk);

//         let mut pk_arr = [0u8; 32];
//         pk_arr.copy_from_slice(&pk);

//         Ok((
//             StaticSecret::from(sk_arr),
//             X25519PublicKey::from(pk_arr),
//         ))
//     }

//     fn generate(path: &Path) -> Result<(StaticSecret, X25519PublicKey)> {
//         let secret = StaticSecret::random_from_rng(rand::thread_rng());
//         let public = X25519PublicKey::from(&secret);

//         fs::write(path.join("secret.key"), secret.as_bytes())?;
//         fs::write(path.join("public.key"), public.as_bytes())?;

//         Ok((secret, public))
//     }

//     pub fn public_key(&self) -> X25519PublicKey {
//         self.public
//     }

//     /* ---------------- PEERS (lock-free) ---------------- */
//     pub fn add_peer(&self, id: String, pk: X25519PublicKey) {
//         self.peers.insert(id, pk);
//     }

//     fn peer_key(&self, id: &str) -> Result<X25519PublicKey> {
//         self.peers
//             .get(id)
//             .map(|v| *v.value())
//             .ok_or_else(|| anyhow!("peer not found"))
//     }

//     /* ---------------- SESSION CACHE (DashMap, no locks) ---------------- */
//     fn session_key(&self, peer: &str) -> Result<SessionKey> {
//         // cache hit
//         if let Some(v) = self.sessions.get(peer) {
//             return Ok(*v.value());
//         }

//         // derive DH
//         let peer_pk = self.peer_key(peer)?;
//         let shared = self.secret.diffie_hellman(&peer_pk);

//         let hk = Hkdf::<Sha256>::new(Some(HKDF_SALT), shared.as_bytes());

//         let mut out = [0u8; 32];
//         hk.expand(SESSION_INFO, &mut out)
//             .map_err(|_| anyhow!("hkdf failed"))?;

//         // cache store
//         self.sessions.insert(peer.to_string(), out);

//         Ok(out)
//     }

//     /* ---------------- CRYPTO ---------------- */
//     pub fn encrypt(&self, peer: &str, msg: &[u8]) -> Result<Vec<u8>> {
//         let key = self.session_key(peer)?;
//         let nonce = cipher::nonce();

//         let ct = cipher::encrypt(msg, &key, &nonce)?;

//         Ok([nonce.to_vec(), ct].concat())
//     }

//     pub fn decrypt(&self, peer: &str, data: &[u8]) -> Result<Vec<u8>> {
//         if data.len() < 12 {
//             return Err(anyhow!("invalid ciphertext"));
//         }

//         let key = self.session_key(peer)?;
//         let (nonce, ct) = data.split_at(12);

//         let nonce: NonceBytes = nonce
//             .try_into()
//             .map_err(|_| anyhow!("invalid nonce"))?;

//         cipher::decrypt(ct, &key, &nonce)
//     }
// }

// /* ---------------- DROP SECURITY ---------------- */
// impl Drop for KeyStore {
//     fn drop(&mut self) {
//         // Zeroizing already handles secret cleanup automatically
//     }
// }

use dashmap::DashMap;
use std::path::PathBuf;

use tokio::fs;

use ed25519_dalek::SigningKey;
use x25519_dalek::{PublicKey as XPublicKey, StaticSecret};

use hkdf::Hkdf;
use sha2::Sha256;

use rand::rngs::OsRng;

type PeerId = String;

use thiserror::Error;

use crate::keyring::cipher;

#[derive(Debug, Error)]
pub enum KeyStoreError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error")]
    Serde,

    #[error("peer not found")]
    PeerNotFound,

    #[error("invalid key")]
    InvalidKey,

    #[error("no session key")]
    NoSession,
}

#[derive(Clone)]
pub struct PeerInfo {
    pub public_key: Vec<u8>,
}

#[derive(Clone)]
pub struct SessionKey {
    pub key: [u8; 32],
}

pub struct KeyStore {
    base: PathBuf,

    signing: SigningKey,
    x_secret: StaticSecret,
    x_public: XPublicKey,

    peers: DashMap<PeerId, PeerInfo>,
    sessions: DashMap<PeerId, SessionKey>,
}

impl KeyStore {
    pub async fn new(force_regenerate: bool) -> Result<Self, KeyStoreError> {
        let base = dirs::home_dir()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "home"))?
            .join(".nyx");

        fs::create_dir_all(&base).await?;

        let sign_path = base.join("sign.key");
        let sk_path = base.join("pvk.key");
        let pk_path = base.join("pbk.key");

        let (signing, x_secret, x_public);

        if !force_regenerate
            && fs::try_exists(&sign_path).await?
            && fs::try_exists(&sk_path).await?
            && fs::try_exists(&pk_path).await?
        {
            // LOAD EXISTING
            let sign_bytes = fs::read(sign_path).await?;
            let sk_bytes = fs::read(sk_path).await?;
            let pk_bytes = fs::read(pk_path).await?;

            signing = SigningKey::from_bytes(&sign_bytes.as_slice().try_into().map_err(|_| KeyStoreError::InvalidKey)?);

            x_secret = StaticSecret::from(sk_bytes.as_slice().try_into().map_err(|_| KeyStoreError::InvalidKey)?);

            x_public = XPublicKey::from(pk_bytes.as_slice().try_into().map_err(|_| KeyStoreError::InvalidKey)?);
        } else {
            // GENERATE NEW
            signing = SigningKey::generate(&mut OsRng);

            x_secret = StaticSecret::random_from_rng(OsRng);
            x_public = XPublicKey::from(&x_secret);

            fs::write(&sign_path, signing.to_bytes()).await?;
            fs::write(&sk_path, x_secret.to_bytes()).await?;
            fs::write(&pk_path, x_public.as_bytes()).await?;
        }

        Ok(Self {
            base,
            signing,
            x_secret,
            x_public,
            peers: DashMap::new(),
            sessions: DashMap::new(),
        })
    }
}

impl KeyStore {
    pub async fn add_peer(&self, peer_id: PeerId, pubkey: Vec<u8>) -> Result<(), KeyStoreError> {
        let peer_dir = self.base.join("peers").join(&peer_id);
        fs::create_dir_all(&peer_dir).await?;

        fs::write(peer_dir.join("public.key"), &pubkey).await?;

        self.peers.insert(peer_id, PeerInfo { public_key: pubkey });

        Ok(())
    }

    pub async fn load_peer(&self, peer_id: &PeerId) -> Result<(), KeyStoreError> {
        let path = self.base.join("peers").join(peer_id).join("public.key");

        let data = fs::read(path).await?;
        self.peers.insert(peer_id.clone(), PeerInfo { public_key: data });

        Ok(())
    }
}

impl KeyStore {
    pub fn derive_shared(&self, peer_id: &PeerId) -> Result<[u8; 32], KeyStoreError> {
        let peer = self.peers.get(peer_id).ok_or(KeyStoreError::PeerNotFound)?;

        let peer_pub = XPublicKey::from(peer.public_key.as_slice().try_into().map_err(|_| KeyStoreError::InvalidKey)?);

        let shared = self.x_secret.diffie_hellman(&peer_pub);

        let hk = Hkdf::<Sha256>::new(None, shared.as_bytes());

        let mut out = [0u8; 32];
        hk.expand(b"nyx-session", &mut out).map_err(|_| KeyStoreError::InvalidKey)?;

        self.sessions.insert(peer_id.clone(), SessionKey { key: out });

        Ok(out)
    }
}

impl KeyStore {
    pub fn encrypt(&self, peer_id: &PeerId, data: &[u8]) -> Result<Vec<u8>, KeyStoreError> {
        let session = self.sessions.get(peer_id).ok_or(KeyStoreError::NoSession)?;

		let out = cipher::encrypt(data, &session.key, &cipher::nonce()).map_err(|_| KeyStoreError::InvalidKey)?;

        Ok(out)
    }
}

impl KeyStore {
    pub fn decrypt(&self, peer_id: &PeerId, data: &[u8]) -> Result<Vec<u8>, KeyStoreError> {
        let session = self.sessions.get(peer_id).ok_or(KeyStoreError::NoSession)?;

        if data.len() < 12 {
            return Err(KeyStoreError::InvalidKey);
        }

        let (nonce, ciphertext) = data.split_at(12);
		let nonce_bytes: cipher::NonceBytes = nonce.try_into().map_err(|_| KeyStoreError::InvalidKey)?;

		cipher::decrypt(ciphertext, &session.key, &nonce_bytes).map_err(|_| KeyStoreError::InvalidKey)
    }
}
