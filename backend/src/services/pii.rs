use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit, Nonce, Tag};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::config::pii::Pii;

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;
const TRACKING_TOKEN_BYTES: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum PiiCryptoError {
    #[error("PII encryption key is empty")]
    MissingKey,
    #[error("PII encryption key encoding is invalid")]
    InvalidKeyEncoding,
    #[error("PII encryption key must decode to 32 bytes (AES-256)")]
    InvalidKeyLength,
    #[error("unable to obtain random bytes from OS")]
    RandomGenerationFailed,
    #[error("AES-256-GCM encryption failed")]
    EncryptionFailed,
    #[error("PII ciphertext is invalid or tampered")]
    DecryptionFailed,
    #[error("decrypted PII is not valid UTF-8")]
    InvalidUtf8,
}

pub struct PiiCipher {
    key: [u8; KEY_LEN],
}

impl Drop for PiiCipher {
    fn drop(&mut self) {
        self.key.fill(0);
    }
}

impl PiiCipher {
    pub fn from_config() -> Result<Self, PiiCryptoError> {
        let config = laravel::config();
        let raw = &config.section::<Pii>().encryption_key;
        Self::from_env_value(raw)
    }

    pub fn from_raw_key(key: [u8; KEY_LEN]) -> Self {
        Self { key }
    }

    pub fn from_env_value(raw: &str) -> Result<Self, PiiCryptoError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(PiiCryptoError::MissingKey);
        }

        let decoded = if let Some(b64) = trimmed.strip_prefix("base64:") {
            BASE64_STANDARD
                .decode(b64.trim())
                .map_err(|_| PiiCryptoError::InvalidKeyEncoding)?
        } else if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            hex::decode(trimmed).map_err(|_| PiiCryptoError::InvalidKeyEncoding)?
        } else {
            BASE64_STANDARD
                .decode(trimmed)
                .map_err(|_| PiiCryptoError::InvalidKeyEncoding)?
        };

        let key: [u8; KEY_LEN] = decoded.try_into().map_err(|_| PiiCryptoError::InvalidKeyLength)?;
        Ok(Self { key })
    }

    /// Encrypts a UTF-8 PII value using AES-256-GCM with a fresh 96-bit CSPRNG nonce.
    /// Wire layout matches ADR-0003: `nonce (12 bytes) || ciphertext || tag (16 bytes)`.
    pub fn encrypt_str(&self, plaintext: &str) -> Result<Vec<u8>, PiiCryptoError> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| PiiCryptoError::RandomGenerationFailed)?;

        let cipher = Aes256Gcm::new_from_slice(&self.key).map_err(|_| PiiCryptoError::InvalidKeyLength)?;
        let nonce = Nonce::<Aes256Gcm>::try_from(&nonce_bytes[..]).map_err(|_| PiiCryptoError::EncryptionFailed)?;

        let mut buffer = plaintext.as_bytes().to_vec();
        let tag = cipher
            .encrypt_inout_detached(&nonce, b"", buffer.as_mut_slice().into())
            .map_err(|_| PiiCryptoError::EncryptionFailed)?;

        let mut out = Vec::with_capacity(NONCE_LEN + buffer.len() + TAG_LEN);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&buffer);
        out.extend_from_slice(tag.as_ref());
        Ok(out)
    }

    pub fn decrypt_str(&self, blob: &[u8]) -> Result<String, PiiCryptoError> {
        if blob.len() < NONCE_LEN + TAG_LEN {
            return Err(PiiCryptoError::DecryptionFailed);
        }

        let (nonce_bytes, body_and_tag) = blob.split_at(NONCE_LEN);
        let (ciphertext, tag_bytes) = body_and_tag.split_at(body_and_tag.len() - TAG_LEN);

        let cipher = Aes256Gcm::new_from_slice(&self.key).map_err(|_| PiiCryptoError::InvalidKeyLength)?;
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce_bytes).map_err(|_| PiiCryptoError::DecryptionFailed)?;
        let tag = Tag::<Aes256Gcm>::try_from(tag_bytes).map_err(|_| PiiCryptoError::DecryptionFailed)?;

        let mut buffer = ciphertext.to_vec();
        cipher
            .decrypt_inout_detached(&nonce, b"", buffer.as_mut_slice().into(), &tag)
            .map_err(|_| PiiCryptoError::DecryptionFailed)?;

        String::from_utf8(buffer).map_err(|_| PiiCryptoError::InvalidUtf8)
    }

    pub fn encrypt_optional(&self, value: Option<&str>) -> Result<Option<Vec<u8>>, PiiCryptoError> {
        value.map(|text| self.encrypt_str(text)).transpose()
    }

    pub fn decrypt_optional(&self, blob: Option<&[u8]>) -> Result<Option<String>, PiiCryptoError> {
        blob.map(|bytes| self.decrypt_str(bytes)).transpose()
    }
}

/// Masks a phone number while keeping short leading/trailing recognition hints (e.g. `0812*****890`).
pub fn mask_phone(phone: &str) -> String {
    let trimmed = phone.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let len = chars.len();

    if len <= 4 {
        return "*".repeat(len);
    }

    let (prefix, suffix) = if len <= 8 { (2, 2) } else { (4, 3) };
    mask_middle(&chars, prefix, suffix)
}

/// Masks an identity document number (e.g. 16-digit NIK -> `3273********0001`).
pub fn mask_id_doc_number(id_doc_number: &str) -> String {
    let trimmed = id_doc_number.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let len = chars.len();

    if len <= 4 {
        return "*".repeat(len);
    }

    let (prefix, suffix) = if len <= 8 { (2, 2) } else { (4, 4) };
    mask_middle(&chars, prefix, suffix)
}

fn mask_middle(chars: &[char], prefix: usize, suffix: usize) -> String {
    let len = chars.len();
    let hidden = len.saturating_sub(prefix + suffix);
    let mut out = String::with_capacity(len);
    for ch in &chars[..prefix] {
        out.push(*ch);
    }
    for _ in 0..hidden {
        out.push('*');
    }
    for ch in &chars[len - suffix..] {
        out.push(*ch);
    }
    out
}

/// Generates a 32-byte CSPRNG guest tracking token encoded in URL-safe base64 (without padding).
pub fn generate_tracking_token() -> Result<String, PiiCryptoError> {
    let mut bytes = [0u8; TRACKING_TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| PiiCryptoError::RandomGenerationFailed)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Returns the lowercase SHA-256 hex digest persisted in `visits.tracking_token_hash`.
pub fn hash_tracking_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

/// Constant-time comparison between a caller tracking token and the stored SHA-256 hex digest.
pub fn verify_tracking_token(token: &str, expected_hash_hex: &str) -> bool {
    let Ok(expected) = hex::decode(expected_hash_hex.trim()) else {
        return false;
    };
    if expected.len() != 32 {
        return false;
    }

    let actual = Sha256::digest(token.as_bytes());
    bool::from(actual.as_slice().ct_eq(&expected))
}
