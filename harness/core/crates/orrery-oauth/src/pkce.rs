//! PKCE (RFC 7636), `S256` only.
//!
//! `plain` is not offered: it exists for clients that cannot hash, and every
//! client this crate serves can.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use orrery_provider::ProviderError;
use sha2::{Digest, Sha256};

/// A verifier and the challenge derived from it.
#[derive(Clone, PartialEq, Eq)]
pub struct Pkce {
    /// Sent with the token exchange. Never shown to anybody.
    pub verifier: String,
    /// Sent on the authorize URL: `BASE64URL(SHA256(verifier))`.
    pub challenge: String,
}

impl std::fmt::Debug for Pkce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pkce")
            .field("challenge", &self.challenge)
            .finish_non_exhaustive()
    }
}

impl Pkce {
    /// A fresh pair: 32 random bytes, base64url without padding (43 chars,
    /// inside the RFC's 43..=128).
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when the OS has no randomness to give.
    pub fn new() -> Result<Self, ProviderError> {
        Ok(Self::from_verifier(random_token(32)?))
    }

    /// The pair for a known verifier. What a test pins the challenge with.
    #[must_use]
    pub fn from_verifier(verifier: impl Into<String>) -> Self {
        let verifier = verifier.into();
        let challenge = challenge(&verifier);
        Self {
            verifier,
            challenge,
        }
    }
}

/// `BASE64URL(SHA256(verifier))`, no padding.
#[must_use]
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// `bytes` random bytes as base64url without padding: a verifier, a `state`.
///
/// # Errors
///
/// [`ProviderError::Auth`] when the OS has no randomness to give.
pub fn random_token(bytes: usize) -> Result<String, ProviderError> {
    let mut buf = vec![0u8; bytes];
    getrandom::getrandom(&mut buf)
        .map_err(|e| ProviderError::Auth(format!("no randomness for the sign-in: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}
