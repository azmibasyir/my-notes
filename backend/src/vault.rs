//! Encryption and unlock state for the credential vault.
//!
//! Secrets are encrypted with XChaCha20-Poly1305. The 32-byte key lives in a
//! separate file and never enters SQLite. The item id is bound as associated
//! data so a ciphertext cannot be moved to another row.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use sqlx::SqlitePool;

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
const VERSION_PREFIX: &str = "v1.";

pub struct VaultState {
    cipher: XChaCha20Poly1305,
    unlocks: Mutex<HashMap<String, DateTime<Utc>>>,
}

impl VaultState {
    /// Loads the key file, creating a new one only when the vault is empty.
    /// A missing key with existing rows is a hard error: silently generating a
    /// new key would make every stored secret unreadable.
    pub async fn load(key_file: &Path, pool: &SqlitePool) -> Result<Self> {
        let key = load_or_create_key(key_file, pool).await?;
        Ok(Self::from_key(key))
    }

    fn from_key(key: [u8; KEY_LEN]) -> Self {
        let cipher = XChaCha20Poly1305::new_from_slice(&key)
            .expect("a 32-byte key is always valid for XChaCha20-Poly1305");
        Self {
            cipher,
            unlocks: Mutex::new(HashMap::new()),
        }
    }

    pub fn encrypt(&self, item_id: &str, plaintext: &str) -> Result<String> {
        let mut nonce = [0u8; NONCE_LEN];
        rand::rngs::OsRng.fill_bytes(&mut nonce);

        let ciphertext = self
            .cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: item_id.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("vault encryption failed"))?;

        let mut blob = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&ciphertext);
        Ok(format!("{VERSION_PREFIX}{}", STANDARD.encode(blob)))
    }

    pub fn decrypt(&self, item_id: &str, encoded: &str) -> Result<String> {
        let payload = encoded
            .strip_prefix(VERSION_PREFIX)
            .context("unsupported vault ciphertext version")?;
        let blob = STANDARD
            .decode(payload)
            .context("vault ciphertext is not valid base64")?;
        if blob.len() < NONCE_LEN + TAG_LEN {
            bail!("vault ciphertext is too short");
        }

        let (nonce, ciphertext) = blob.split_at(NONCE_LEN);
        let plaintext = self
            .cipher
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: item_id.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("vault decryption failed"))?;

        String::from_utf8(plaintext).context("vault plaintext is not valid UTF-8")
    }

    /// Starts or refreshes the unlock window for one session token.
    pub fn unlock(&self, session_token: &str, minutes: i64) -> DateTime<Utc> {
        let expires_at = Utc::now() + Duration::minutes(minutes);
        self.unlocks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(session_token.to_owned(), expires_at);
        expires_at
    }

    pub fn lock(&self, session_token: &str) {
        self.unlocks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(session_token);
    }

    /// Returns the active expiry and prunes an expired entry in the process.
    pub fn expires_at(&self, session_token: &str) -> Option<DateTime<Utc>> {
        let mut unlocks = self
            .unlocks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match unlocks.get(session_token).copied() {
            Some(expires_at) if expires_at > Utc::now() => Some(expires_at),
            Some(_) => {
                unlocks.remove(session_token);
                None
            }
            None => None,
        }
    }
}

async fn load_or_create_key(path: &Path, pool: &SqlitePool) -> Result<[u8; KEY_LEN]> {
    match fs::read(path) {
        Ok(bytes) => return key_from_bytes(&bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("vault key file is unreadable"),
    }

    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM vault_items")
        .fetch_one(pool)
        .await?;
    if existing > 0 {
        bail!("vault key file is missing; existing vault items cannot be decrypted");
    }

    let mut key = [0u8; KEY_LEN];
    rand::rngs::OsRng.fill_bytes(&mut key);
    write_key_file(path, &key)?;
    Ok(key)
}

fn key_from_bytes(bytes: &[u8]) -> Result<[u8; KEY_LEN]> {
    if bytes.len() != KEY_LEN {
        bail!("vault key file must contain exactly {KEY_LEN} bytes");
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(bytes);
    Ok(key)
}

fn write_key_file(path: &Path, key: &[u8; KEY_LEN]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let mut file = options.open(path)?;
        file.write_all(key)?;
        file.sync_all()?;
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(key)?;
        file.sync_all()?;
    }

    Ok(())
}

/// Test-only constructor that skips the key file.
#[cfg(test)]
fn test_state(key: [u8; KEY_LEN]) -> VaultState {
    VaultState::from_key(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> VaultState {
        test_state([7u8; KEY_LEN])
    }

    #[test]
    fn round_trips_utf8_values() {
        let vault = state();
        for plaintext in ["rahasia", "p@ssw0rd dengan spasi", "🔐 kunci", ""] {
            let encrypted = vault.encrypt("item-1", plaintext).unwrap();
            assert!(encrypted.starts_with("v1."));
            if !plaintext.is_empty() {
                assert!(!encrypted.contains(plaintext));
            }
            assert_eq!(vault.decrypt("item-1", &encrypted).unwrap(), plaintext);
        }
    }

    #[test]
    fn uses_a_fresh_nonce_each_time() {
        let vault = state();
        let first = vault.encrypt("item-1", "same").unwrap();
        let second = vault.encrypt("item-1", "same").unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn rejects_tampering() {
        let vault = state();
        let encrypted = vault.encrypt("item-1", "rahasia").unwrap();
        let mut bytes = STANDARD
            .decode(encrypted.strip_prefix(VERSION_PREFIX).unwrap())
            .unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        let tampered = format!("{VERSION_PREFIX}{}", STANDARD.encode(bytes));
        assert!(vault.decrypt("item-1", &tampered).is_err());
    }

    #[test]
    fn binds_ciphertext_to_the_item_id() {
        let vault = state();
        let encrypted = vault.encrypt("item-1", "rahasia").unwrap();
        assert!(vault.decrypt("item-2", &encrypted).is_err());
    }

    #[test]
    fn rejects_a_different_key() {
        let encrypted = state().encrypt("item-1", "rahasia").unwrap();
        let other = test_state([9u8; KEY_LEN]);
        assert!(other.decrypt("item-1", &encrypted).is_err());
    }

    #[test]
    fn expires_old_unlocks() {
        let vault = state();
        assert!(vault.expires_at("token").is_none());
        vault.unlock("token", -1);
        assert!(vault.expires_at("token").is_none());
    }

    #[test]
    fn lock_removes_the_entry() {
        let vault = state();
        vault.unlock("token", 15);
        assert!(vault.expires_at("token").is_some());
        vault.lock("token");
        assert!(vault.expires_at("token").is_none());
    }
}
