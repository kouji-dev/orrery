//! Web Push without a third-party push library: RFC 8291 payload encryption
//! (`aes128gcm`, RFC 8188) and RFC 8292 VAPID (ES256 JWT), on `p256`,
//! `hkdf` and `aes-gcm`.
//!
//! `VAPID_PRIVATE_KEY` is base64url of the raw 32-byte P-256 scalar;
//! `orrery-cloud vapid-keys` prints a fresh pair. The public half is served at
//! `GET /api/v1/push/vapid` for `PushManager.subscribe({applicationServerKey})`.

use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes128Gcm, Nonce};
use async_trait::async_trait;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::{PublicKey, SecretKey};
use sha2::Sha256;

use crate::crypto::{b64_decode, b64url, random_bytes};
use crate::integrations::{PushError, PushSender, PushTarget};

/// One record holds the whole payload; ours are a few hundred bytes.
pub const RECORD_SIZE: u32 = 4096;

pub struct Vapid {
    key: SigningKey,
    subject: String,
}

impl Vapid {
    pub fn from_base64(private: &str, subject: &str) -> Result<Self, String> {
        let raw = b64_decode(private).ok_or("VAPID_PRIVATE_KEY is not base64url")?;
        let key = SigningKey::from_slice(&raw)
            .map_err(|_| "VAPID_PRIVATE_KEY must be the raw 32-byte P-256 private key (`orrery-cloud vapid-keys`)")?;
        if !(subject.starts_with("mailto:") || subject.starts_with("https://")) {
            return Err(format!(
                "VAPID_SUBJECT `{subject}` must start with `mailto:` or `https://`"
            ));
        }
        Ok(Self {
            key,
            subject: subject.to_string(),
        })
    }

    /// A fresh `(private, public)` pair, both base64url.
    pub fn generate() -> (String, String) {
        loop {
            if let Ok(sk) = SigningKey::from_slice(&random_bytes::<32>()) {
                let public = sk.verifying_key().to_encoded_point(false);
                return (b64url(&sk.to_bytes()), b64url(public.as_bytes()));
            }
        }
    }

    /// The uncompressed public key, base64url: the browser's `applicationServerKey`.
    pub fn public_key(&self) -> String {
        b64url(self.key.verifying_key().to_encoded_point(false).as_bytes())
    }

    /// `vapid t=<jwt>, k=<public key>` for `endpoint`, valid 12 hours.
    pub fn authorization(&self, endpoint: &str, now: u64) -> Result<String, String> {
        let aud = origin(endpoint).ok_or("push endpoint is not an https URL")?;
        let header = b64url(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = serde_json::json!({ "aud": aud, "exp": now + 12 * 3600, "sub": self.subject });
        let claims = b64url(claims.to_string().as_bytes());
        let signing_input = format!("{header}.{claims}");
        let sig: Signature = self.key.sign(signing_input.as_bytes());
        Ok(format!(
            "vapid t={signing_input}.{}, k={}",
            b64url(&sig.to_bytes()),
            self.public_key()
        ))
    }
}

/// `https://push.example.com:8443/x/y` → `https://push.example.com:8443`.
pub fn origin(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .map(|r| ("https", r))
        .or_else(|| url.strip_prefix("http://").map(|r| ("http", r)))?;
    let host = rest.1.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then(|| format!("{}://{host}", rest.0))
}

fn hkdf_expand(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) {
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, out)
        .expect("HKDF output length is valid");
}

/// RFC 8291 encryption of `plaintext` for a subscription's `p256dh` and
/// `auth` (both base64url, as the browser gives them). Returns the body.
pub fn encrypt(p256dh: &str, auth: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let ua_public_bytes = b64_decode(p256dh).ok_or("p256dh is not base64url")?;
    let ua_public =
        PublicKey::from_sec1_bytes(&ua_public_bytes).map_err(|_| "p256dh is not a P-256 point")?;
    let auth_secret = b64_decode(auth).ok_or("auth is not base64url")?;
    if auth_secret.len() != 16 {
        return Err("auth must be 16 bytes".into());
    }
    let as_secret = loop {
        if let Ok(k) = SecretKey::from_slice(&random_bytes::<32>()) {
            break k;
        }
    };
    let as_public = as_secret.public_key().to_sec1_bytes();
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua_public.as_affine());

    // IKM = HKDF(auth_secret, ecdh_secret, "WebPush: info" || 0 || ua_public || as_public)
    let ua_uncompressed = ua_public.to_sec1_bytes();
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(&ua_uncompressed);
    key_info.extend_from_slice(&as_public);
    let mut ikm = [0u8; 32];
    hkdf_expand(&auth_secret, shared.raw_secret_bytes(), &key_info, &mut ikm);

    let salt = random_bytes::<16>();
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hkdf_expand(&salt, &ikm, b"Content-Encoding: aes128gcm\0", &mut cek);
    hkdf_expand(&salt, &ikm, b"Content-Encoding: nonce\0", &mut nonce);

    let mut record = plaintext.to_vec();
    record.push(0x02); // last (and only) record
    if record.len() + 16 > RECORD_SIZE as usize {
        return Err("push payload too large for one record".into());
    }
    let cipher = Aes128Gcm::new_from_slice(&cek).expect("16-byte key");
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &record,
                aad: b"",
            },
        )
        .map_err(|_| "aes128gcm encryption failed")?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + as_public.len() + ct.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(as_public.len() as u8);
    body.extend_from_slice(&as_public);
    body.extend_from_slice(&ct);
    Ok(body)
}

pub struct WebPushSender {
    vapid: Vapid,
    http: reqwest::Client,
}

impl WebPushSender {
    pub fn new(vapid: Vapid, http: reqwest::Client) -> Self {
        Self { vapid, http }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

#[async_trait]
impl PushSender for WebPushSender {
    fn public_key(&self) -> Option<String> {
        Some(self.vapid.public_key())
    }

    async fn send(&self, target: &PushTarget, payload: &str) -> Result<(), PushError> {
        let body =
            encrypt(&target.p256dh, &target.auth, payload.as_bytes()).map_err(PushError::Failed)?;
        let auth = self
            .vapid
            .authorization(&target.endpoint, now_secs())
            .map_err(PushError::Failed)?;
        let resp = self
            .http
            .post(&target.endpoint)
            .header("authorization", auth)
            .header("content-encoding", "aes128gcm")
            .header("content-type", "application/octet-stream")
            .header("ttl", "86400")
            .header("urgency", "high")
            .body(body)
            .send()
            .await
            .map_err(|e| PushError::Failed(format!("push service: {}", e.without_url())))?;
        match resp.status().as_u16() {
            200..=299 => Ok(()),
            404 | 410 => Err(PushError::Gone),
            s => Err(PushError::Failed(format!("push service answered {s}"))),
        }
    }
}
