//! Web Push without a third-party push library: RFC 8291 payload encryption
//! (`aes128gcm`, RFC 8188) and RFC 8292 VAPID (ES256 JWT), on `p256`,
//! `hkdf` and `aes-gcm`.
//!
//! `VAPID_PRIVATE_KEY` is base64url of the raw 32-byte P-256 scalar;
//! `orrery-cloud vapid-keys` prints a fresh pair. The public half is served at
//! `GET /api/v1/push/vapid` for `PushManager.subscribe({applicationServerKey})`.
//!
//! # Where pushes go
//!
//! A subscription's endpoint is a URL the browser hands us, so it is checked
//! twice ([`PushEndpoints`]): at `POST /push/subscriptions` and again before
//! each send. It must be `https://` on a known push service ([`PUSH_HOSTS`]:
//! Google FCM, Mozilla autopush, Apple, Microsoft WNS) or on a host named in
//! `CLOUD_PUSH_ENDPOINT_ALLOW` (comma-separated, `*.example.com` for a
//! domain's subdomains) for a self-hosted push service; never an IP literal,
//! never with userinfo. The sender's client follows no redirects, uses no
//! proxy, and resolves names through [`PublicOnly`], which drops private,
//! loopback, link-local and other non-public addresses: a name that resolves
//! only to those is refused before any connection is made.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

/// The push services every browser subscribes through: Chrome and Android
/// (FCM), Firefox (autopush), Safari (Apple), Edge (WNS).
pub const PUSH_HOSTS: &[&str] = &[
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
    "*.push.services.mozilla.com",
    "*.push.apple.com",
    "*.notify.windows.com",
];

/// The variable naming extra push service hosts (self-hosted services).
pub const PUSH_ALLOW_VAR: &str = "CLOUD_PUSH_ENDPOINT_ALLOW";

/// Which push endpoints the cloud sends to: [`PUSH_HOSTS`] plus `extra`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushEndpoints {
    extra: Vec<String>,
    unchecked: bool,
}

fn host_matches(pattern: &str, host: &str) -> bool {
    match pattern.strip_prefix("*.") {
        Some(domain) => host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.')),
        None => pattern == host,
    }
}

impl PushEndpoints {
    /// The built-in hosts plus `list` (comma- or space-separated host names,
    /// `*.domain` for its subdomains), or which entry is wrong.
    pub fn parse(list: &str) -> Result<Self, String> {
        let mut extra = Vec::new();
        for raw in list
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let h = raw.to_ascii_lowercase();
            let name = h.strip_prefix("*.").unwrap_or(&h);
            let ok = name.contains('.')
                && name.parse::<IpAddr>().is_err()
                && name.split('.').all(|l| {
                    !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                });
            if !ok {
                return Err(format!(
                    "{PUSH_ALLOW_VAR}: `{raw}` is not a host name; list push service hosts like                      `push.example.com` or `*.push.example.com`, comma-separated (no scheme, port, path or IP address)"
                ));
            }
            extra.push(h);
        }
        Ok(Self {
            extra,
            unchecked: false,
        })
    }

    /// Every endpoint passes: tests only, against a mock push service on
    /// loopback. Never built from configuration.
    pub fn unchecked() -> Self {
        Self {
            extra: Vec::new(),
            unchecked: true,
        }
    }

    /// From `CLOUD_PUSH_ENDPOINT_ALLOW`, or which entry is wrong.
    pub fn from_env() -> Result<Self, String> {
        Self::parse(&std::env::var(PUSH_ALLOW_VAR).unwrap_or_default())
    }

    /// The process-wide policy (`main` has already refused a bad value).
    pub fn global() -> &'static Self {
        static P: OnceLock<PushEndpoints> = OnceLock::new();
        P.get_or_init(|| Self::from_env().unwrap_or_default())
    }

    /// The hosts allowed besides [`PUSH_HOSTS`].
    pub fn extra(&self) -> &[String] {
        &self.extra
    }

    /// `Ok` when the cloud may send to `endpoint`, else why not (a sentence
    /// for the person or the log).
    pub fn check(&self, endpoint: &str) -> Result<(), String> {
        if self.unchecked {
            return Ok(());
        }
        let rest = endpoint
            .strip_prefix("https://")
            .ok_or("a push endpoint is the https URL from PushSubscription.endpoint")?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.contains('@') {
            return Err("a push endpoint carries no user name or password".into());
        }
        if authority.starts_with('[') {
            return Err("a push endpoint names its push service, not an IP address".into());
        }
        let host = match authority.rsplit_once(':') {
            Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
            _ => authority,
        }
        .trim_end_matches('.')
        .to_ascii_lowercase();
        if host.is_empty() {
            return Err("a push endpoint is the https URL from PushSubscription.endpoint".into());
        }
        if host.parse::<IpAddr>().is_ok() {
            return Err("a push endpoint names its push service, not an IP address".into());
        }
        let known = PUSH_HOSTS
            .iter()
            .copied()
            .chain(self.extra.iter().map(String::as_str))
            .any(|p| host_matches(p, &host));
        if known {
            Ok(())
        } else {
            Err(format!(
                "`{host}` is not a known push service (FCM, Mozilla, Apple, WNS); a self-hosted                  one is added to {PUSH_ALLOW_VAR} on the server"
            ))
        }
    }
}

/// Whether `ip` is a public unicast address a push may go to.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_v4(v4);
            }
            let s = v6.segments();
            let nat64 = s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0];
            if nat64 {
                let [a, b] = s[6].to_be_bytes();
                let [c, d] = s[7].to_be_bytes();
                return public_v4(Ipv4Addr::new(a, b, c, d));
            }
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // site-local fec0::/10
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // discard 100::/64
                || v6 == Ipv6Addr::from([0u8; 16]))
        }
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0
        || (a == 100 && (64..128).contains(&b)) // shared address space (CGNAT)
        || (a == 192 && b == 0 && c == 0) // IETF protocol assignments
        || (a == 198 && (18..20).contains(&b)) // benchmarking
        || a >= 240) // reserved
}

/// The push client's resolver: the system's, minus every address that is not
/// public ([`is_public`]). A name left with none is an error, so no request
/// reaches an internal host however its DNS is set up.
#[derive(Clone, Copy, Debug, Default)]
pub struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let public: Vec<SocketAddr> = all.into_iter().filter(|a| is_public(a.ip())).collect();
            if public.is_empty() {
                return Err(format!(
                    "push service `{host}` resolves to no public address (private, loopback and link-local are refused)"
                )
                .into());
            }
            Ok(Box::new(public.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// The HTTP client pushes go out on: no redirects, no proxy, [`PublicOnly`]
/// name resolution, 30 seconds a send.
pub fn push_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("orrery-cloud")
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .dns_resolver(PublicOnly)
        .build()
        .map_err(|e| format!("push http client: {e}"))
}

pub struct WebPushSender {
    vapid: Vapid,
    http: reqwest::Client,
    endpoints: PushEndpoints,
}

impl WebPushSender {
    /// A sender on [`push_client`] that sends to [`PushEndpoints::global`].
    pub fn new(vapid: Vapid) -> Result<Self, String> {
        Ok(Self::with(
            vapid,
            push_client()?,
            PushEndpoints::global().clone(),
        ))
    }

    /// A sender on `http` (tests: a client trusting a mock push service).
    pub fn with(vapid: Vapid, http: reqwest::Client, endpoints: PushEndpoints) -> Self {
        Self {
            vapid,
            http,
            endpoints,
        }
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
        // Checked again here: a row stored before the allow-list, or a host
        // since taken off `CLOUD_PUSH_ENDPOINT_ALLOW`, is dropped, not sent to.
        if let Err(why) = self.endpoints.check(&target.endpoint) {
            tracing::warn!(reason = %why, "push subscription refused; removing it");
            return Err(PushError::Gone);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_push_services_pass_and_others_are_refused() {
        let p = PushEndpoints::default();
        for ok in [
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://updates.push.services.mozilla.com/wpush/v2/abc",
            "https://web.push.apple.com/QGx",
            "https://wns2-par02p.notify.windows.com/w/?token=x",
            "https://FCM.googleapis.com:443/fcm/send/abc",
        ] {
            assert!(p.check(ok).is_ok(), "{ok}: {:?}", p.check(ok));
        }
        for bad in [
            "http://fcm.googleapis.com/fcm/send/abc",
            "https://push.example/abc",
            "https://evil.com/?x=fcm.googleapis.com",
            "https://fcm.googleapis.com.evil.com/x",
            "https://notify.windows.com.evil.com/x",
            "https://push.apple.com/x",
            "https://127.0.0.1/x",
            "https://[::1]/x",
            "https://169.254.169.254/latest/meta-data",
            "https://user@fcm.googleapis.com/x",
            "https://fcm.googleapis.com@10.0.0.1/x",
            "https://",
        ] {
            assert!(p.check(bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn self_hosted_services_are_named_in_the_allow_list() {
        let p = PushEndpoints::parse("push.example.org, *.selfpush.net").unwrap();
        assert!(p.check("https://push.example.org/x").is_ok());
        assert!(p.check("https://a.selfpush.net/x").is_ok());
        assert!(p.check("https://selfpush.net/x").is_err());
        assert!(p.check("https://other.example.org/x").is_err());
        for bad in [
            "https://push.example.org",
            "10.0.0.1",
            "push.example.org/x",
            "*.",
            "localhost",
        ] {
            let e = PushEndpoints::parse(bad).unwrap_err();
            assert!(e.contains(PUSH_ALLOW_VAR), "{e}");
        }
        assert_eq!(PushEndpoints::parse("").unwrap(), PushEndpoints::default());
    }

    #[test]
    fn only_public_addresses_are_dialled() {
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2001:db8::1",
        ] {
            assert!(
                !is_public(private.parse().unwrap()),
                "{private} counted as public"
            );
        }
        for public in [
            "142.250.74.106",
            "2a00:1450:4007:80e::200a",
            "64:ff9b::8efa:4a6a",
        ] {
            assert!(
                is_public(public.parse().unwrap()),
                "{public} counted as private"
            );
        }
    }

    #[tokio::test]
    async fn the_resolver_refuses_a_name_with_only_private_addresses() {
        use reqwest::dns::Resolve;
        let e = match PublicOnly.resolve("localhost".parse().unwrap()).await {
            Ok(a) => panic!("localhost resolved to {:?}", a.collect::<Vec<_>>()),
            Err(e) => e.to_string(),
        };
        assert!(e.contains("no public address"), "{e}");
    }

    #[tokio::test]
    async fn the_push_client_follows_no_redirect() {
        // A loopback listener answering 302 to an internal address. The test
        // client resolves nothing (an IP URL), so only the redirect policy is
        // under test here; `PublicOnly` is tested above.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s
                    .write_all(b"HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        });
        let client = push_client().unwrap();
        let r = client.get(format!("http://{addr}/")).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 302);
    }
}
