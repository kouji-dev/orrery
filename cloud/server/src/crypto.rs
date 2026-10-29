//! Random tokens, hashes and the vault (envelope encryption, decision 0007).
//!
//! Each account has a random 256-bit data key (DEK). The DEK is stored wrapped
//! with AES-256-GCM under a key-encryption key derived from CLOUD_MASTER_KEY by
//! HKDF-SHA256 (salt = account id). Secret values are sealed with the DEK, with
//! the account, layer and key name bound in as associated data.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use hkdf::Hkdf;
use sha2::{Digest, Sha256};

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf).expect("OS random source");
    buf
}

pub fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .ok()
        .or_else(|| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(s)
                .ok()
        })
}

/// `<prefix>_<43 chars of base64url>`: 256 bits of entropy.
pub fn new_token(prefix: &str) -> String {
    format!("{prefix}_{}", b64url(&random_bytes::<32>()))
}

pub fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Constant-time equality for shared secrets. Both sides are hashed first,
/// so neither the content nor the secret's length leaks through timing.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let (da, db) = (Sha256::digest(a), Sha256::digest(b));
    da.iter()
        .zip(db.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// `ABCD-EFGH` from an alphabet with no look-alikes (no 0/O, 1/I).
pub fn user_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let raw = random_bytes::<8>();
    let chars: String = raw
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect();
    format!("{}-{}", &chars[..4], &chars[4..])
}

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("vault: decryption failed (wrong master key or tampered data)")]
    Decrypt,
    #[error("vault: malformed stored key")]
    Malformed,
}

#[derive(Clone)]
pub struct Vault {
    master: [u8; 32],
}

pub struct Sealed {
    pub ciphertext: Vec<u8>,
    pub nonce: [u8; 12],
}

impl Vault {
    pub fn new(master: [u8; 32]) -> Self {
        Self { master }
    }

    fn kek(&self, account_id: &str) -> Aes256Gcm {
        let hk = Hkdf::<Sha256>::new(Some(account_id.as_bytes()), &self.master);
        let mut okm = [0u8; 32];
        hk.expand(b"orrery-cloud/vault/kek/v1", &mut okm)
            .expect("32 bytes is a valid HKDF length");
        Aes256Gcm::new_from_slice(&okm).expect("32-byte key")
    }

    /// A fresh data key for `account_id`, returned wrapped for storage.
    pub fn new_wrapped_dek(&self, account_id: &str) -> Sealed {
        self.wrap_dek(account_id, &random_bytes::<32>())
    }

    /// Wrap an existing data key (master key rotation).
    pub fn wrap_dek(&self, account_id: &str, dek: &[u8; 32]) -> Sealed {
        seal_with(&self.kek(account_id), account_id.as_bytes(), dek)
    }

    pub fn unwrap_dek(
        &self,
        account_id: &str,
        wrapped: &[u8],
        nonce: &[u8],
    ) -> Result<[u8; 32], VaultError> {
        let plain = open_with(&self.kek(account_id), account_id.as_bytes(), wrapped, nonce)?;
        plain.try_into().map_err(|_| VaultError::Malformed)
    }

    pub fn seal(dek: &[u8; 32], aad: &str, plaintext: &[u8]) -> Sealed {
        let cipher = Aes256Gcm::new_from_slice(dek).expect("32-byte key");
        seal_with(&cipher, aad.as_bytes(), plaintext)
    }

    pub fn open(
        dek: &[u8; 32],
        aad: &str,
        ciphertext: &[u8],
        nonce: &[u8],
    ) -> Result<Vec<u8>, VaultError> {
        let cipher = Aes256Gcm::new_from_slice(dek).expect("32-byte key");
        open_with(&cipher, aad.as_bytes(), ciphertext, nonce)
    }
}

/// Associated data that binds a sealed value to its owner, layer and key.
pub fn value_aad(account_id: &str, layer: &str, key: &str) -> String {
    format!("{account_id}\u{0}{layer}\u{0}{key}")
}

fn seal_with(cipher: &Aes256Gcm, aad: &[u8], plaintext: &[u8]) -> Sealed {
    let nonce = random_bytes::<12>();
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .expect("AES-GCM encryption does not fail for in-memory buffers");
    Sealed { ciphertext, nonce }
}

fn open_with(
    cipher: &Aes256Gcm,
    aad: &[u8],
    ciphertext: &[u8],
    nonce: &[u8],
) -> Result<Vec<u8>, VaultError> {
    if nonce.len() != 12 {
        return Err(VaultError::Malformed);
    }
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| VaultError::Decrypt)
}

/// What the web sees instead of a secret: never the value; at most its last 4
/// characters, and only when the secret is long enough that 4 reveal nothing useful.
pub fn mask_hint(secret: &str) -> String {
    let n = secret.chars().count();
    if n >= 16 {
        let tail: String = secret.chars().skip(n - 4).collect();
        format!("••••{tail}")
    } else {
        "••••".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_wrap_roundtrip_and_aad_binding() {
        let v = Vault::new([1u8; 32]);
        let w = v.new_wrapped_dek("acct-1");
        let dek = v.unwrap_dek("acct-1", &w.ciphertext, &w.nonce).unwrap();
        assert!(
            v.unwrap_dek("acct-2", &w.ciphertext, &w.nonce).is_err(),
            "wrapped DEK is bound to its account"
        );
        let s = Vault::seal(&dek, "a|user|providers.x.apiKey", b"sk-123");
        assert_eq!(
            Vault::open(&dek, "a|user|providers.x.apiKey", &s.ciphertext, &s.nonce).unwrap(),
            b"sk-123"
        );
        assert!(Vault::open(&dek, "a|user|providers.y.apiKey", &s.ciphertext, &s.nonce).is_err());
        assert!(
            Vault::new([2u8; 32])
                .unwrap_dek("acct-1", &w.ciphertext, &w.nonce)
                .is_err()
        );
    }

    #[test]
    fn ct_eq_compares_content_of_any_length() {
        assert!(ct_eq(b"secret", b"secret"));
        assert!(!ct_eq(b"secret", b"secreT"));
        assert!(!ct_eq(b"secret", b"secret-longer"));
        assert!(!ct_eq(b"", b"x"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn user_code_shape() {
        let c = user_code();
        assert_eq!(c.len(), 9);
        assert_eq!(&c[4..5], "-");
    }
}
