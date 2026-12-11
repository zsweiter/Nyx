use dirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum VaultError {
    #[error("Vault operation failed: {0}")]
    OperationFailed(String),

    #[error("File not found: {0}")]
    FileNotFound(String),

    #[error("Invalid data format: {0}")]
    InvalidDataFormat(String),

    #[error("IO error: {0}")]
    IoError(#[from] io::Error),
}

/// Simple key-value store for storing secrets
#[derive(Serialize, Deserialize, Clone, Default)]
struct Store {
    /// Map of key names to their values (as strings)
    data: std::collections::HashMap<String, String>,
}

/// Manager for storing and retrieving secrets in the filesystem
pub struct SecretManager {
    /// Path to the storage file
    storage_path: PathBuf,
    /// In-memory cache of the store
    store: Store,
}

impl SecretManager {
    /// Create a new SecretManager instance
    ///
    /// # Arguments
    /// * `app_name` - Name of the application (used to determine storage directory)
    /// * `user_name` - Optional user name for multi-user systems
    pub fn new(app_name: &str, user_name: Option<&str>) -> Self {
        // Determine the config directory using dirs crate
        let mut config_dir = dirs::config_dir().expect("Failed to get config directory");

        // Create app-specific directory: {config_dir}/{app_name}/
        config_dir.push(app_name);
        if let Some(user) = user_name {
            config_dir.push(user);
        }

        // Ensure the directory exists
        let _ = fs::create_dir_all(&config_dir);

        // Set the storage file path
        let storage_path = config_dir.join("secrets.json");

        // Load existing store or create new one
        let store = Self::load_store(&storage_path).unwrap_or_default();

        Self {
            storage_path,
            store,
        }
    }

    /// Load the store from disk
    fn load_store<P: AsRef<Path>>(path: P) -> Result<Store, VaultError> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Store::default());
        }

        let contents = fs::read_to_string(path)?;
        let store: Store = serde_json::from_str(&contents)
            .map_err(|e| VaultError::InvalidDataFormat(e.to_string()))?;

        Ok(store)
    }

    /// Save the store to disk
    fn save_store(&self) -> Result<(), VaultError> {
        let contents = serde_json::to_string(&self.store)
            .map_err(|e| VaultError::InvalidDataFormat(e.to_string()))?;

        fs::write(&self.storage_path, contents)?;
        Ok(())
    }

    /// Set a secret value
    ///
    /// # Arguments
    /// * `key` - The key to store the secret under
    /// * `value` - The secret value to store
    pub fn set_secret(&mut self, key: &str, value: &str) -> Result<(), VaultError> {
        self.store.data.insert(key.to_string(), value.to_string());
        self.save_store()?;
        Ok(())
    }

    /// Get a secret value
    ///
    /// # Arguments
    /// * `key` - The key to retrieve
    ///
    /// # Returns
    /// * `Ok(Some(value))` if the key exists
    /// * `Ok(None)` if the key doesn't exist
    /// * `Err(VaultError)` if there was an error
    pub fn get_secret(&self, key: &str) -> Result<Option<String>, VaultError> {
        Ok(self.store.data.get(key).cloned())
    }

    /// Delete a secret
    ///
    /// # Arguments
    /// * `key` - The key to delete
    pub fn delete_secret(&mut self, key: &str) -> Result<(), VaultError> {
        self.store.data.remove(key);
        self.save_store()?;
        Ok(())
    }

    /// Check if a key exists
    ///
    /// # Arguments
    /// * `key` - The key to check
    ///
    /// # Returns
    /// * `Ok(true)` if the key exists
    /// * `Ok(false)` if the key doesn't exist
    /// * `Err(VaultError)` if there was an error
    pub fn has_key(&self, key: &str) -> Result<bool, VaultError> {
        Ok(self.store.data.contains_key(key))
    }
}

// Alias for backward compatibility with existing code
pub type KeyringError = VaultError;
pub type SecretEntry = String;
